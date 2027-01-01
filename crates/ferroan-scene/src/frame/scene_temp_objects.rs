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
//     (CleanTempObjects 6010-6030, the heartbeat caller and its
//       m_cleaningTemps latch 1856-1865, the m_update_temp_cleaning field 391,
//       its config read 1159 and FrameTime 864, the 2-arg DeleteSceneObject
//       overload 2923-2926 and the 3-arg body 2934-2983, UnlinkSceneObject
//       2992-3015, the GetEntities snapshot 5992)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (the m_expires field 562 with no initialiser, the Expires property
//       840-845, ResetExpire 2153-2156, AddFlag 2158-2170, RemFlag 3207-3210,
//       the Flags setter 1605-1614, FromXml's re-stamp 2588-2590 and the
//       AddSittingAvatar/RemoveSittingAvatar mirrors 5863-5882 and 5892-5914)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (IsTemporary 523-527, GetSittingAvatarsCount 6777-6781, the
//       UpdatePartFlags fan-out 5443-5455)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (the four AddSittingAvatar callers 1465, 3528, 3747, 3922 and the one
//       RemoveSittingAvatar caller 3423)
//   Source/OpenSim.Framework.Monitoring/WorkManager.cs and
//   Source/OpenSim.Framework/Util.cs (RunInThreadPool 250-253 and the
//     FireAndForget wrapper 3412-3415, cited for the thread the pin runs the
//     sweep on and the exception it swallows; neither is ported)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q849 (P2.8k) — the end of a temporary object: the sweep that deletes a group
//! whose `TemporaryOnRez` bit has run its minute, and the frame gate that runs
//! it.
//!
//! The pin owns this in `Scene.CleanTempObjects` (`Scene.cs` 6010-6030 at Pin10
//! `7dbaf74dd6`), called from the heartbeat on `Frame % m_update_temp_cleaning == 0`
//! (1856-1865) behind the `m_cleaningTemps` latch. Its four tests, in its order:
//! the group is not deleted, its **root** carries `PrimFlags.TemporaryOnRez`,
//! `GetSittingAvatarsCount()` is 0, and `RootPart.Expires` is at or behind
//! `DateTime.UtcNow` — then `DeleteSceneObject(grp, false)`, the 2-arg overload
//! that forwards with `removeScripts: true` (2923-2926) and is therefore the
//! same door a viewer derez, a Delete without trash and the OAR clear take.
//! Ferroan's counterpart of that door is [`Scene::delete_without_trash`], which
//! removes the group, queues and flushes its storage delete, stands its sitters
//! up and sends the immediate and the delayed kill to every open viewer.
//!
//! The deadline itself is not here: it lives in
//! [`StoredScene::temp_expiry`], written by the six production paths that put the
//! bit on or seed it, retired by the seven that take it off, and read by nothing
//! but this sweep. What this file adds is the frame's half —
//! [`Scene::clean_temp_objects`], the candidate walk, the sitter figure and the
//! gate [`Scene::update_temp_cleaning_every_n_frames`] in `frame/run.rs`'s tick,
//! read at the open from `[Startup]
//! UpdateTempCleaningEveryNSeconds` and bounded (`temp_cleaning_interval`).
//!
//! Four shapes differ from the pin, and [docs/found/Q849.md](../../../../docs/found/Q849.md)
//! records each with its figure:
//!
//! - **The candidate list.** The pin snapshots `GetEntities()` — every object in
//!   the region — and tests each one's root flag, so a pass costs the region's
//!   object count every 180 frames. Ferroan walks
//!   [`StoredScene::temp_expiry_roots`], the parts holding a deadline, so a pass
//!   costs the region's temporary parts. The two lists agree on every part Ferroan
//!   can hold, and the agreement is maintained rather than assumed: every part a
//!   restore admits with the bit on is seeded into the deadline table as already
//!   expired at [`StoredScene::admit`], because the pin reads the same part's
//!   unstamped `m_expires` — `DateTime.MinValue`, `SceneObjectPart.cs` 562 at
//!   Pin10 `7dbaf74dd6` — as behind `DateTime.UtcNow` and deletes it at 6024.
//!   Before that seed a restored root carried the bit with no entry, was not a
//!   candidate of any pass, and no other reader of its bit existed, so it stayed
//!   for the life of the region. The pin never stores one
//!   (`SimulationDataService.cs` 72-79) nor archives one
//!   (`ArchiveWriteRequest.cs` 238), so the state arrives from a row Ferroan did
//!   not write; Q451's review names the case and
//!   `a_restored_temporary_root_leaves_on_the_first_sweep_a_marked_one_does_not`
//!   in `tests/derez_transfer_ownership_replay.rs` witnesses it.
//! - **The thread.** The pin fires the sweep on the work-manager pool (1859-1861,
//!   `WorkManager.cs` 250-253) and clears the latch inside the callback, whose
//!   `Util.FireAndForget` wrapper swallows every exception (`Util.cs` 3412-3415):
//!   a throw between the set and the clear leaves the latch set forever with
//!   nothing reading it out, and temp cleaning stays off for the rest of the
//!   region's life. Ferroan runs it on the frame thread like every other leg of
//!   `Scene.Update` (D6) and has no latch.
//! - **The sitting figure.** The pin reads the group's own `m_sittingAvatars`,
//!   which every presence kind feeds. [`Scene::temp_sitter_roots`] collects the
//!   same figure over the region's presences once per pass, the shape
//!   [`Scene::autoreturn_sitter_roots`] takes for the parcel sweep — and keeps NPC
//!   sitters, where that one drops them, because the block it serves drops them
//!   and this one does not.
//! - **The clock.** `ResetExpire` adds `new TimeSpan(600000000)` — exactly 60 s —
//!   to `DateTime.UtcNow`, and the sweep compares against `DateTime.UtcNow` too,
//!   so both sides are ticks on one epoch and [`StoredScene::temp_expiry`] holds
//!   them as such (`viewer_cache::utc_ticks`). The pin's *period* is the other
//!   figure: `[Startup] UpdateTempCleaningEveryNSeconds` counts frames although
//!   its name says seconds (`Scene.cs` 1159 against 1857), so its default of 180
//!   is about 16.4 s at the shipped `FrameTime = 0.0909`
//!   (`RegionServerDefaults.ini` 204, read at `Scene.cs` 1146 over the
//!   constructor's `0.0908f` at 864) and a 60 s object really dies between 60 and
//!   76.4 s in. Ferroan's frame is its own heartbeat, so the period stays a frame
//!   count of *that* heartbeat; the key is read and bounded at open
//!   (`temp_cleaning_interval`, `region.temp-cleaning-frames`), and the figure a
//!   configured 180 means here is Ferroan's frame rate's and not the pin's.
//!
//! One race here has no guard, and the pin puts none on it either: a group whose
//! deadline is due is deleted while its crossing is in flight. The pin's sweep
//! runs on the work-manager pool beside `CrossAsyncCore` (1859-1861) and its four
//! tests (6020-6025) name no transit, so an expired, unseated group that is in
//! transit is removed and both kills go out. Ferroan matches that. The
//! crossing's later reply finds the group already gone, and every step of it is a
//! no-op or an answer the pin's own late reply gets: `end_crossing_left`'s
//! `remove_group` answers false and queues no second row delete,
//! `end_crossing_kept` clears the transit ids before its `hidden` test and
//! returns nothing, and `finish_crossing` drops the queued updates that are not
//! kills and clears the mark either way (`frame.rs` `finish_crossing`). A queued
//! kill survives that reply, because the pin's drain loop reads one ahead of the
//! `inTransit` test (`LLClientView.cs` 5055-5061 against 5070) and nothing in its
//! crossing path removes one — `ClearUpdateSchedule` clears the part's `UpdateFlag`
//! word (`SceneObjectPart.cs` 2083) and not the queue — so "both kills go out"
//! above holds all the way to the viewer and not only to the delete. The
//! neighbour region is still sent the `CreateObject` the crossing carried, which
//! is the pin's outcome for the same race.

use super::*;

impl Scene {
    /// `Scene.CleanTempObjects` (`Scene.cs` 6010-6030 at Pin10), on the frame
    /// gate `frame/run.rs` sets.
    ///
    /// The candidate list is the deadline table's roots and nothing else, so the
    /// pass is empty — one map read — in a region with no temporary object, which
    /// is the ordinary case. Each candidate is tested as the pin tests it: the bit
    /// still on, its second test (6022), its first — `!IsDeleted` (6020) — needing
    /// no counterpart because a group that left holds no entry, `remove_group`
    /// retiring them with their owners; then a deadline to compare and nobody
    /// sitting on it, the last two in the opposite order from the pin's (6024),
    /// which no observation can see, both being tests and neither having a side
    /// effect. A candidate whose bit has come off loses its entry, because the
    /// pin's `RemFlag` leaves the stale `m_expires` behind and only the flag gate
    /// makes that harmless; one that fails the clock or a sitter keeps it and
    /// rides the next due frame, as the pin's does.
    ///
    /// A candidate in transit is not held back. The pin names no transit among its
    /// four tests (6020-6025) and fires the sweep on the work-manager pool beside
    /// a crossing, so an expired, unseated group that is crossing is removed with
    /// both kills; the module doc above records what the crossing's later reply
    /// finds.
    ///
    /// The deletions run after the walk, so a group the walk refused cannot be
    /// followed by a delete of the same id inside one pass, and the pin's
    /// snapshot-then-delete shape (5992, 6013) is kept: the list is taken before
    /// anything is deleted.
    pub(super) fn clean_temp_objects(&mut self) {
        let roots = self.objects.temp_expiry_roots();
        if roots.is_empty() {
            return;
        }
        let now = crate::viewer_cache::utc_ticks();
        let sitters = self.temp_sitter_roots();
        let mut due: Vec<u32> = Vec::new();
        for root in roots {
            if self.objects.root_is_temporary(root) != Some(true) {
                self.objects.retire_temp_expiry(root);
                continue;
            }
            let Some(expires) = self.objects.temp_expiry_ticks(root) else {
                continue;
            };
            if sitters.contains(&root) {
                continue;
            }
            if expires <= now {
                due.push(root);
            }
        }
        for root in due {
            // The pin's `DeleteSceneObject(grp, false)` (6025) and Ferroan's
            // deleted-object door: the group leaves, its row delete is queued and
            // flushed, its sitters stand and every open viewer gets the kill. The
            // answer is ignored as the pin's is — a candidate the walk admitted is
            // a live root, so the only false is a group that left inside this
            // pass, and there is nothing to undo.
            self.delete_without_trash(root);
        }
    }

    /// The roots with a sitting avatar, NPC sitters included: the region-wide
    /// figure of `SceneObjectGroup.GetSittingAvatarsCount()`
    /// (`SceneObjectGroup.cs` 6777-6781), which `ScenePresence`'s five
    /// `AddSittingAvatar`/`RemoveSittingAvatar` callers feed for every presence
    /// kind (1465, 3423, 3528, 3747, 3922) and which no attachment path ever
    /// touches — a worn object is not a sitting one, so an attachment carrying the
    /// bit stays eligible, as the pin's does.
    ///
    /// One walk per pass and a lookup per candidate, the shape
    /// [`Scene::autoreturn_sitter_roots`] takes and for the reason it gives: the
    /// pin's own list is the group's and short, while Ferroan's sits live on the
    /// presence. Unlike that set this one keeps NPCs, because
    /// `CleanTempObjects` compares the count and not a parcel rule, and unlike
    /// [`Scene::sitters_of_group`] this one keeps child agents, whose sits are in
    /// the pin's list too.
    fn temp_sitter_roots(&self) -> HashSet<u32> {
        self.presences
            .values()
            .filter_map(|avatar| {
                avatar
                    .seat
                    .as_ref()
                    .map(|seat| seat.part)
                    .or_else(|| avatar.body.sitting_on().map(|seat| seat.part))
            })
            .filter_map(|part| self.objects.root_of_uuid(part))
            .collect()
    }
}
