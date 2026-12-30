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
//   Source/OpenSim.Region.Framework/Scenes/GodController.cs
//     (the level fields 53-60, the constructor's fold 114-129,
//      CanBeGod 156-159, UpdateGodLevels 161-198, RequestGodMode
//      213-222 and SyncViewerState 200-211)
// at Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `GodController`'s mutable god levels (Q858).
//!
//! The pin keeps one of these per [`ScenePresence`], and the four levels it
//! carries move at runtime: the viewer's own `RequestGodlikePowers` reaches
//! `UpdateGodLevels` through `RequestGodMode` (`ScenePresence.cs`
//! 5122-5131), and the level it lands on is what the viewer is told. This
//! module is that state machine and nothing else — no presence, no scene, no
//! client. The rights level it starts from is the region's answer
//! (`StaffGate::rights_god_level`, `GodController.cs` 135-154) and the two
//! config keys that fold it are the region's too (`GodController.cs`
//! 103-112); everything here is arithmetic on integers the two halves agree
//! on, so the whole of the toggle can be measured without a scene.
//!
//! The four levels are the pin's, named as it names them: `rights` is
//! `m_rightsGodLevel`, the level the viewer's rights earn and no setting
//! raises above; `viewer_god_level` is `m_viewergodlevel`, the level the
//! viewer is shown and the one `GrantGodlikePowers` carries; `god_level` is
//! `m_godlevel`, which under `implicit_gods` stays at the rights level
//! whatever the viewer does; and `last_level_to_viewer` is
//! `m_lastLevelToViewer`, the level the viewer was last told, which is what
//! suppresses a second identical answer.
//!
//! `ScenePresence.IsGod` and `.IsViewerUIGod` are the two booleans the
//! controller writes at 128-129, 167-168 and 196-197, and both are a
//! threshold on a level here — 200 — so [`Self::is_god`] and
//! [`Self::viewer_ui_god`] are the fields rather than stored copies of them.
//! That is the one place this port does not carry a value the C# stores: the
//! pin writes `false` to both in `UpdateGodLevels`' `!CanBeGod()` branch
//! (163-170) and to the threshold result in the other (196-197), and a level
//! below 200 gives `false` from the threshold either way.
//!
//! Three of the controller's methods are not ported on this row, and none of
//! them has a caller here: `State`/`SetState` (224-246), the child-agent
//! hand-off's OSD; `HasMovedAway` (248-256), the reset `ScenePresence.cs`
//! 7611 makes when a presence leaves the region; and the `UserLevel` setter
//! (261), which nothing in the pin calls. `docs/found/Q858.md` records what
//! each would change and what the row ships instead. Q759's third FIX added the
//! `m_userLevel` *field* beside them — 53, written once at 66 — with the getter
//! [`GodController::user_level`] and the builder that fills it; the setter stays
//! unported, and the field is therefore fixed for the presence's life exactly as
//! the pin's is. `SyncViewerState`
//! (200-211), the arrival-time resend `ScenePresence.cs` 2478 makes once a
//! movement completes, is ported as [`GodController::sync_viewer_state`] and
//! called from the arrival arm.

/// The level a viewer must reach for either flag to be true
/// (`GodController.cs` 128-129, 157, 196-197).
///
/// The same 200 is spelled `GOD_USER_LEVEL` in the two places that already
/// carried it — `StaffGate` in `ferroan-region`, which is the rights level
/// this module is fed from, and `frame::scene_parcel_freeze_eject`, whose
/// god checks read a presence's own level. All three are the pin's one
/// threshold; this is the one the controller compares against.
pub const GOD_LEVEL: i32 = 200;

/// `GodController`'s six level fields and the one config key that steers
/// them. Built by [`GodController::new`] at a viewer's attach and moved by
/// [`GodController::request_god_mode`] while it is attached.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GodController {
    /// `m_rightsGodLevel` (`GodController.cs` 55): the region's
    /// `CalcRightsGodLevel`. Fixed for the presence's life — the pin's
    /// `UserLevel` setter (261) is never called anywhere in the tree, and
    /// the comment at 132-134 says the level is "assumed static until user
    /// leaves region".
    rights: i32,
    /// `m_allowGodActionsWithoutGodMode` (51), the `implicit_gods` key
    /// (110-112): god actions are permitted without the viewer being in god
    /// mode, which keeps `m_godlevel` at the rights level whatever the viewer
    /// asks for.
    allow_god_actions_without_god_mode: bool,
    /// `m_viewergodlevel` (57): "the level seen by viewers".
    viewer_god_level: i32,
    /// `m_godlevel` (59): "new level that can be fixed or
    /// equal to godlevel, according to options".
    god_level: i32,
    /// `m_lastLevelToViewer` (60): the level already sent, so a toggle that
    /// lands where the viewer already is sends nothing.
    last_level_to_viewer: i32,
    /// `m_userLevel` (53): the account level the presence was constructed with
    /// (`ScenePresence.cs` 1209-1213 pass `account.UserLevel`, or 0 when
    /// `GetUserAccount` returns null at 1208), set once at 66 and never moved by
    /// the constructor's own arithmetic. Q759's third FIX added it: the pin's
    /// group-create gate (`GroupsModule.cs` 985) reads this and not the account
    /// service, so an account level whose cache entry has expired cannot take a
    /// still-present resident's permission away from them. The setter (261) stays
    /// unported — nothing in the pin calls it — so this is written once, by
    /// [`GodController::with_user_level`], at construction.
    user_level: i32,
}

impl GodController {
    /// `GodController`'s constructor, from `m_rightsGodLevel` on
    /// (`GodController.cs` 114-129).
    ///
    /// `implicit_gods` wins over `automatic_gods`: the constructor's first
    /// branch (116-120) fills `m_godlevel` with the rights level and clears
    /// `m_forceGodModeAlwaysOn`, so a region with both keys on shows the
    /// viewer no god mode until it asks for one. With neither key the levels
    /// stay at zero and both flags read false, which is the shipped
    /// `[Permissions]` section.
    pub fn new(rights: i32, implicit_gods: bool, automatic_gods: bool) -> Self {
        let mut controller = Self {
            rights,
            allow_god_actions_without_god_mode: implicit_gods,
            ..Self::default()
        };
        if implicit_gods {
            controller.god_level = rights;
        } else if automatic_gods {
            controller.viewer_god_level = rights;
            controller.god_level = rights;
        }
        controller
    }

    /// Set `m_userLevel` (66), the account level the presence is constructed
    /// with, and hand back the controller.
    ///
    /// A builder and not a fourth argument to [`GodController::new`], because
    /// the two levels arrive from two different places and not every caller has
    /// both. The rights level is arithmetic the region does
    /// (`StaffGate::rights_god_level`); the account level is a fetch
    /// (`StaffGate::god_level`), and a caller that only wants the god flags from
    /// a rights level it already holds has no account level to give. The pin's
    /// one constructor takes both because it is called from one place,
    /// `ScenePresence.cs` 1209-1218, which has both in hand.
    ///
    /// Leaving it out reads `m_userLevel` as 0, which is what the constructor's
    /// null-account branch (`ScenePresence.cs` 1214-1218) stores and what
    /// [`GodController::new`]'s default already gives.
    #[must_use]
    pub fn with_user_level(mut self, user_level: i32) -> Self {
        self.user_level = user_level;
        self
    }

    /// `GodController.UserLevel` (258-262): the account level this presence was
    /// constructed with.
    ///
    /// The pin's readers of it are gates that ask "is this resident allowed",
    /// not "is this viewer a god": the group-create level
    /// (`Addons/OpenSim.Addons.Groups/GroupsModule.cs` 985, which Q759's third
    /// FIX ports), the upload level (`BunchOfCaps.cs` 491,
    /// `AssetTransactionModule.cs` 254), the HGFriends level
    /// (`HGFriendsModule.cs` 134) and the grid-god branch of
    /// `CalcRightsGodLevel` (138-139). Ferroan reads the first; the rest are
    /// rows that have not been ported.
    #[must_use]
    pub fn user_level(&self) -> i32 {
        self.user_level
    }

    /// `GodController.CanBeGod` (156-159): the rights level alone, with no
    /// setting in front of it. Below 200 the toggle can only clear.
    pub fn can_be_god(&self) -> bool {
        self.rights >= GOD_LEVEL
    }

    /// `ScenePresence.IsGod` (128, 167, 196): `m_godlevel >= 200`.
    pub fn is_god(&self) -> bool {
        self.god_level >= GOD_LEVEL
    }

    /// `ScenePresence.IsViewerUIGod` (129, 168, 197): `m_viewergodlevel >=
    /// 200`. The frame's hide checks read this one.
    pub fn viewer_ui_god(&self) -> bool {
        self.viewer_god_level >= GOD_LEVEL
    }

    /// `m_viewergodlevel` (57), as `ViwerUIGodLevel`'s getter (264-267) reads
    /// it — the pin's own spelling of that property keeps the typo, and the
    /// child-agent update at `ScenePresence.cs` 4797 compares it to decide
    /// whether a god-level change alone forces a rebuild.
    pub fn viewer_god_level(&self) -> i32 {
        self.viewer_god_level
    }

    /// `m_godlevel` (59), as `GodLevel`'s getter (269-272) reads it: the
    /// level the kick's "no god wars" guards compare (`GodsModule.cs` 195,
    /// 204, 230, 312).
    pub fn god_level(&self) -> i32 {
        self.god_level
    }

    /// `m_lastLevelToViewer` (60).
    pub fn last_level_to_viewer(&self) -> i32 {
        self.last_level_to_viewer
    }

    /// `GodController.UpdateGodLevels` (161-198), the whole of it.
    ///
    /// `viewer_state` is the viewer's own request. Below the rights level of
    /// 200 both levels go to zero and nothing else is read (163-170). At or
    /// above it, `implicit_gods` fixes `m_godlevel` at the rights level and
    /// moves only the viewer's half (173-181); otherwise the two move
    /// together, both to the rights level or both to zero (182-195).
    pub fn update_god_levels(&mut self, viewer_state: bool) {
        if !self.can_be_god() {
            self.viewer_god_level = 0;
            self.god_level = 0;
            return;
        }
        if self.allow_god_actions_without_god_mode {
            self.viewer_god_level = if viewer_state { self.rights } else { 0 };
            self.god_level = self.rights;
        } else if viewer_state {
            self.viewer_god_level = self.rights;
            self.god_level = self.rights;
        } else {
            self.viewer_god_level = 0;
            self.god_level = 0;
        }
    }

    /// `GodController.RequestGodMode` (213-222): the toggle a viewer's
    /// `RequestGodlikePowers` reaches.
    ///
    /// The answer is the level to send, or `None` when the viewer is already
    /// at the level it was last told — the pin's own guard at 217, which
    /// makes a second identical request silent. `m_lastLevelToViewer` is
    /// moved here rather than after the send, as the pin moves it at 220: the
    /// send cannot fail, and the two orderings leave the same state.
    ///
    /// The level goes out as the pin's `(uint)m_viewergodlevel` cast to the
    /// packet's single byte (`LLClientView.cs` 3520), so a rights level of
    /// 300 reads as 44 on the wire; [`Self::viewer_god_level`] keeps the
    /// unwrapped value the pin's own comparisons use.
    pub fn request_god_mode(&mut self, god: bool) -> Option<i32> {
        self.update_god_levels(god);
        if self.last_level_to_viewer == self.viewer_god_level {
            return None;
        }
        self.last_level_to_viewer = self.viewer_god_level;
        Some(self.viewer_god_level)
    }

    /// `GodController.SyncViewerState` (200-211): the arrival-time resend.
    ///
    /// `ScenePresence.CompleteMovement` calls this once a movement completes
    /// (`ScenePresence.cs` 2478), after `MakeRootAgent` has cleared
    /// `IsChildAgent` (1484) and before the layer data and initial avatar
    /// sends (2482, 2492). The viewer is told the level its controller
    /// already holds: `automatic_gods` fills both levels with the rights
    /// level at construction (122-126), so a region owner or grid god
    /// arrives at their level without asking for it, and
    /// `m_lastLevelToViewer` starts at zero (60), so the first sync always
    /// answers.
    ///
    /// The answer is the level to send, or `None` when the viewer was already
    /// told this one — the pin's own guard at 202. `m_lastLevelToViewer` is
    /// moved before the child-agent check (205 before 207), as the pin moves
    /// it: a child agent still marks the level as sent but sends nothing.
    /// Ferroan's only caller is the arrival arm, where the viewer is always
    /// root, so `child` is always `false` there; the parameter keeps the
    /// port's shape and the pin's ordering.
    pub fn sync_viewer_state(&mut self, child: bool) -> Option<i32> {
        if self.last_level_to_viewer == self.viewer_god_level {
            return None;
        }
        self.last_level_to_viewer = self.viewer_god_level;
        if child {
            return None;
        }
        Some(self.viewer_god_level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The constructor's fold over the two config keys and the rights level,
    /// read off `GodController.cs` 114-129.
    #[test]
    fn the_constructor_folds_the_rights_level_under_either_key() {
        for (implicit, automatic) in [(false, false), (true, false), (false, true), (true, true)] {
            for rights in [0, 199, 200, 210, 220, 300] {
                let god = GodController::new(rights, implicit, automatic);
                // implicit_gods wins: the first branch clears
                // m_forceGodModeAlwaysOn (119), so the viewer's half stays
                // at zero with both keys on.
                let expected_viewer = if implicit || !automatic { 0 } else { rights };
                let expected_god = if implicit || automatic { rights } else { 0 };
                assert_eq!(
                    god.viewer_god_level(),
                    expected_viewer,
                    "viewer {implicit}/{automatic}/{rights}"
                );
                assert_eq!(
                    god.god_level(),
                    expected_god,
                    "god {implicit}/{automatic}/{rights}"
                );
                assert_eq!(god.viewer_ui_god(), expected_viewer >= GOD_LEVEL);
                assert_eq!(god.is_god(), expected_god >= GOD_LEVEL);
                assert_eq!(god.last_level_to_viewer(), 0);
            }
        }
    }

    /// `m_userLevel` (53) is stored once and nothing in the controller moves it:
    /// Q759's third FIX added the field so `GroupsModule.CreateGroup` 985 could
    /// read the presence's own account level, and the pin's only writer is the
    /// constructor at 66.
    #[test]
    fn the_account_level_is_stored_once_and_the_toggle_does_not_move_it() {
        // Left unset it reads 0, which is what the pin's null-account branch
        // stores (`ScenePresence.cs` 1214-1218) and what `Default` gives.
        assert_eq!(GodController::new(200, false, true).user_level(), 0);

        let plain = GodController::new(200, false, true);
        let stored = plain.with_user_level(5);
        assert_eq!(stored.user_level(), 5);

        // The field is not an input to the constructor's fold here. The pin
        // folds `m_userLevel >= 200` into its rights level inside
        // `CalcRightsGodLevel` (138-139), which the region does as
        // `StaffGate::rights_god_level`'s second argument (`ferroan-region`
        // `staff.rs` 1102-1106), so the fold is spent before a controller
        // exists and setting the level afterwards cannot move a derived level.
        for (implicit, automatic) in [(false, false), (true, false), (false, true), (true, true)] {
            for rights in [0, 199, 200, 240] {
                let before = GodController::new(rights, implicit, automatic);
                let after = before.with_user_level(rights + 100);
                assert_eq!(before.viewer_god_level(), after.viewer_god_level());
                assert_eq!(before.god_level(), after.god_level());
                assert_eq!(before.is_god(), after.is_god());
                assert_eq!(before.viewer_ui_god(), after.viewer_ui_god());
            }
        }

        // And the toggle leaves it alone, which is what lets the frame's mirror
        // be rewritten at every toggle with the same value it was written with
        // at attach (`frame/scene_god_mode.rs` 125).
        let mut toggled = stored;
        assert_eq!(toggled.request_god_mode(true), Some(200));
        assert_eq!(toggled.user_level(), 5);
        assert_eq!(toggled.request_god_mode(false), Some(0));
        assert_eq!(toggled.user_level(), 5);
    }

    /// `UpdateGodLevels` (161-198) over both keys and both rights sides.
    #[test]
    fn update_moves_both_levels_together_unless_god_actions_are_implicit() {
        for implicit in [false, true] {
            for rights in [0, 199, 200, 220] {
                for viewer_state in [false, true] {
                    let mut god = GodController::new(rights, implicit, false);
                    god.update_god_levels(viewer_state);
                    let can = rights >= GOD_LEVEL;
                    // `m_viewergodlevel` follows the viewer under either key
                    // (174-180 and 184-186), so the two branches the pin
                    // writes separately agree here and one test reads them as
                    // one. `m_godlevel` is the rights level whenever
                    // `implicit_gods` holds it there (173-181) and follows the
                    // viewer otherwise (182-195), which is the disagreement
                    // the recording's off step carries.
                    let expected_viewer = if !can || !viewer_state { 0 } else { rights };
                    let expected_god = if !can {
                        0
                    } else if implicit || viewer_state {
                        rights
                    } else {
                        0
                    };
                    assert_eq!(god.viewer_god_level(), expected_viewer);
                    assert_eq!(god.god_level(), expected_god);
                }
            }
        }
    }

    /// `RequestGodMode` (213-222): the answer, and the guard that makes a
    /// repeated request silent.
    #[test]
    fn request_answers_once_per_level_and_then_says_nothing() {
        let mut god = GodController::new(220, false, false);
        assert_eq!(god.request_god_mode(true), Some(220));
        assert_eq!(god.last_level_to_viewer(), 220);
        // The viewer is already at 220 and was already told so.
        assert_eq!(god.request_god_mode(true), None);
        assert_eq!(god.request_god_mode(false), Some(0));
        assert_eq!(god.request_god_mode(false), None);
        assert_eq!(god.request_god_mode(true), Some(220));
    }

    /// `SyncViewerState` (200-211): the arrival-time resend. The guard at
    /// 202 makes a second identical sync silent, and the ordering at 205
    /// before 207 moves `m_lastLevelToViewer` before the child-agent check,
    /// so a child still marks the level as sent.
    #[test]
    fn sync_answers_the_arrival_level_once_and_marks_a_child_silent() {
        // automatic_gods fills both levels with the rights level at
        // construction (122-126), and m_lastLevelToViewer starts at zero, so
        // the first sync answers the rights level.
        let mut automatic = GodController::new(200, false, true);
        assert_eq!(automatic.sync_viewer_state(false), Some(200));
        assert_eq!(automatic.last_level_to_viewer(), 200);
        // A second sync is silent: the viewer was already told 200.
        assert_eq!(automatic.sync_viewer_state(false), None);
        // A toggle moves `m_lastLevelToViewer` with the level it answers
        // (`RequestGodMode` 220), so the arrival sync after one is silent: the
        // viewer was already told the level it now holds. Off takes both levels
        // to zero (182-195) and on brings them back, and neither leaves the two
        // fields apart for the sync to find.
        automatic.request_god_mode(false);
        assert_eq!(automatic.last_level_to_viewer(), 0);
        assert_eq!(automatic.sync_viewer_state(false), None);
        automatic.request_god_mode(true);
        assert_eq!(automatic.last_level_to_viewer(), 200);
        assert_eq!(automatic.sync_viewer_state(false), None);

        // implicit_gods fills only m_godlevel (116-120), leaving
        // m_viewergodlevel at zero. The sync compares 0 to 0 and is silent.
        let mut implicit = GodController::new(200, true, false);
        assert_eq!(implicit.sync_viewer_state(false), None);
        assert_eq!(implicit.last_level_to_viewer(), 0);

        // A child agent marks the level as sent but sends nothing (205
        // before 207): the guard at 202 passes, the assignment runs, then the
        // child check returns before the send.
        let mut child = GodController::new(200, false, true);
        assert_eq!(child.sync_viewer_state(true), None);
        assert_eq!(child.last_level_to_viewer(), 200);
        // A follow-up sync is now silent: the child already marked 200 sent.
        assert_eq!(child.sync_viewer_state(false), None);
    }

    /// A rights level under 200 clears both levels whatever the viewer asks
    /// for (`GodController.cs` 163-170), and never answers a level above
    /// zero.
    #[test]
    fn a_viewer_who_can_not_be_god_is_answered_nothing() {
        let mut god = GodController::new(199, false, false);
        assert!(!god.can_be_god());
        assert_eq!(god.request_god_mode(true), None);
        assert_eq!(god.viewer_god_level(), 0);
        assert_eq!(god.god_level(), 0);
        assert!(!god.is_god());
        assert!(!god.viewer_ui_god());

        let mut implicit = GodController::new(199, true, false);
        // The constructor's first branch (116-120) filled m_godlevel with the
        // rights level, 199, and its last two lines (128-129) then set both
        // flags to the threshold — `(199 >= 200)` — so the level is stored and
        // neither flag is true. That is the one place this port reads a flag
        // as a threshold rather than a stored value, and 199 is where the two
        // readings could part company: a stored `m_IsGod` the constructor left
        // at its field initialiser would read false here too, but one it set
        // from `m_allowGodActionsWithoutGodMode` alone would read true.
        assert_eq!(implicit.god_level(), 199);
        assert!(!implicit.is_god());
        assert!(!implicit.viewer_ui_god());
        // The toggle takes the `!CanBeGod()` branch (163-170), which zeroes
        // both levels and writes both flags false.
        implicit.update_god_levels(true);
        assert_eq!(implicit.god_level(), 0);
        assert_eq!(implicit.viewer_god_level(), 0);
        assert!(!implicit.is_god());
    }

    /// The byte the wire carries: `LLClientView.cs` 3520's `(byte)AdminLevel`
    /// over the `(uint)` cast at `GodController.cs` 219.
    #[test]
    fn the_answer_truncates_to_the_packets_one_byte() {
        let mut god = GodController::new(300, false, false);
        let level = god.request_god_mode(true).expect("a level to send");
        assert_eq!(level, 300);
        assert_eq!(level as u8, 44u8);
        // A negative rights level cannot be a god, so the branch at 163-170
        // answers before the cast is reached and the viewer is told nothing.
        let mut negative = GodController {
            rights: -1,
            ..GodController::default()
        };
        assert_eq!(negative.request_god_mode(true), None);
    }
}
