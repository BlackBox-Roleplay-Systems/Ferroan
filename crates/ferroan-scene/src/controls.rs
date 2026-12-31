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
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (the ScriptControlled enum and ScriptControllers struct 46-67,
//      IgnoredControls and LastCommands 305-306,
//      RegisterControlEventsToScript 6455-6512,
//      UnRegisterControlEventsToScript 6651-6677,
//      SendControlsToScripts 6679-6741 and RemoveIgnoredControls
//      6743-6765)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! One presence's taken-controls state (Q475, P4.G9.1): the registrations
//! `llTakeControls` leaves, the ignored and last-command words the viewer's
//! agent updates move, and the two pure rules over them — the control words
//! `SendControlsToScripts` computes from an update's flags, and the ignored
//! control filter `HandleAgentUpdate` runs over the movement half.
//!
//! The pin keeps this state on the `ScenePresence` under one lock
//! (`scriptedcontrols`, 6490 and 6657); Ferroan's frame thread owns the
//! presence and runs single-threaded (D39), so the lock has no counterpart
//! and the state lives on the frame's `Avatar`. The registration dictionary's
//! enumeration order is the pin's: a .NET `Dictionary` walks its entries in
//! insertion order while none is removed and a re-registration of a live key
//! keeps its place, which the `Vec` here reproduces — replace in place, push
//! when new, `retain` removes.
//!
//! Three parts of the pin's methods have no counterpart here, each recorded
//! in `docs/found/Q475.md`: the `MouseDown` write at 6739 (the field is
//! private and nothing in the pin reads it — a write-only state), the
//! physics actor's `OnPhysicsRequestingCameraData` hooks beside the add and
//! remove (6517-6540, the camera-data feed the animation rows also leave,
//! Ferroan's physics camera path reading no per-registration hook), and the
//! engine-side `TriggerScriptControlsReleased` listeners (the parcel recheck
//! and the core-release lifecycle, whose Ferroan wiring is the permission
//! lifecycle's follow-on rows).
//!
//! No cap and no new limit id, because the pin's bound on this dictionary is
//! its prune, not a ceiling: a registration is keyed by the calling script's
//! own item id — the pin's `m_itemID`, the one id a scene call carries — so
//! one script leaves one entry on one presence however often it re-takes, the
//! entries die with the presence and with the release, and the control words
//! are fixed-width. A registration whose item is
//! deleted, de-rezzed or reset while its granter stays logged in is not yet
//! pruned here: the pin prunes those through `RemoveScriptsPermissions`
//! (`SceneObjectPartInventory.cs` 874, 919, 963) and script teardown
//! (`XMRInstRun.cs` 923), rows this one defers, so the vector can hold a
//! stale entry and its ignore bit until the granter departs
//! (`docs/found/Q475.md` carries the follow-on).

use uuid::Uuid;

/// `ScriptControlled.CONTROL_ZERO` (48): the empty word.
pub(crate) const CONTROL_ZERO: u32 = 0;
// The six direction words (49-54) map one-to-one onto the `CONTROL_FLAG_NORM_MASK`
// bits, which `control_words` folds in as the pin folds the mask (6704) without
// naming each, so the production path never references them alone; the unit
// tests do, as the enum's readout. The allow carries the same reading as
// `prim_flags.rs`'s.
/// `ScriptControlled.CONTROL_FWD` (49).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const CONTROL_FWD: u32 = 1;
/// `ScriptControlled.CONTROL_BACK` (50).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const CONTROL_BACK: u32 = 2;
/// `ScriptControlled.CONTROL_LEFT` (51).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const CONTROL_LEFT: u32 = 4;
/// `ScriptControlled.CONTROL_RIGHT` (52).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const CONTROL_RIGHT: u32 = 8;
/// `ScriptControlled.CONTROL_UP` (53).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const CONTROL_UP: u32 = 16;
/// `ScriptControlled.CONTROL_DOWN` (54).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const CONTROL_DOWN: u32 = 32;
/// `ScriptControlled.CONTROL_ROT_LEFT` (55).
pub(crate) const CONTROL_ROT_LEFT: u32 = 256;
/// `ScriptControlled.CONTROL_ROT_RIGHT` (56).
pub(crate) const CONTROL_ROT_RIGHT: u32 = 512;
/// `ScriptControlled.CONTROL_LBUTTON` (57), 268435456 — the bit
/// `AGENT_CONTROL_LBUTTON_DOWN` sits on.
pub(crate) const CONTROL_LBUTTON: u32 = 1 << 28;
/// `ScriptControlled.CONTROL_ML_LBUTTON` (58), 1073741824 — the bit
/// `AGENT_CONTROL_ML_LBUTTON_DOWN` sits on.
pub(crate) const CONTROL_ML_LBUTTON: u32 = 1 << 30;

/// `ScriptControllers` (61-67): one registration's four fields. `object_id`
/// is the pin's `objectID`, the part's `ParentGroup.UUID` — the group root's
/// UUID for a child, the part's own for a root — which the stand-up and
/// forced-release paths read; Ferroan's row leaves them unread for now and
/// records the entry anyway, as the pin stores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScriptControllers {
    /// `objectID`: the group's UUID.
    pub object_id: Uuid,
    /// `itemID`: the calling script's item.
    pub item_id: Uuid,
    /// `ignoreControls`: the controls this registration keeps the viewer's
    /// movement from (the `RemoveIgnoredControls` leg).
    pub ignore_controls: u32,
    /// `eventControls`: the controls this registration hears (the
    /// `SendControlsToScripts` leg).
    pub event_controls: u32,
}

/// One `control` event the pin's `SendControlsToScripts` posts to one
/// registration: the item, `localHeld` and `localChange` (6722-6724).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ControlEvent {
    /// The registration's item — the post's key.
    pub item: Uuid,
    /// `localHeld`: the held controls within the registration's mask.
    pub held: u32,
    /// `localChange`: the changed bits, `localHeld ^ localLast`.
    pub changed: u32,
}

/// One presence's control state: `scriptedcontrols`, `IgnoredControls` (305)
/// and `LastCommands` (306).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ControlState {
    /// `scriptedcontrols`, in the pin's dictionary enumeration order.
    registrations: Vec<(Uuid, ScriptControllers)>,
    /// `IgnoredControls`: the union of what the registrations ignore, with
    /// the pin's own per-transition rules (6474-6503).
    pub ignored_controls: u32,
    /// `LastCommands`: the control words the last `SendControlsToScripts`
    /// computed (6738).
    pub last_commands: u32,
}

impl ControlState {
    /// Whether any registration holds this item — the pin's
    /// `HasScriptControls` (6612-6619), read under the same lock the pin
    /// registers under.
    pub(crate) fn has_script_controls(&self, item: Uuid) -> bool {
        self.registrations.iter().any(|(id, _)| *id == item)
    }

    /// The registrations, in the pin's enumeration order, for the read-out
    /// seam and the tests.
    pub(crate) fn registrations(&self) -> &[(Uuid, ScriptControllers)] {
        &self.registrations
    }

    /// `RegisterControlEventsToScript`'s state half (6455-6512): the
    /// registration object's three `pass_on`/`accept` legs over
    /// `IgnoredControls` and the dictionary write or removal. The packet
    /// legs (`SendTakeControls`, 6461-6462 and 6510) and the released event
    /// (6511-6512) belong to the caller, which owns the viewer and the
    /// script thread; the answer says whether the pin would have raised it
    /// (the `released` local at 6490-6503).
    ///
    /// The pin compares the two words for equality with 0 and 1, so any
    /// other value takes neither leg: the registration is added with the
    /// empty words and `IgnoredControls` is untouched (6474-6489), and the
    /// removal leg at 6492 needs `pass_on == 1 && accept == 0` exactly.
    pub(crate) fn register(
        &mut self,
        controls: u32,
        accept: i32,
        pass_on: i32,
        object_id: Uuid,
        item_id: Uuid,
    ) -> bool {
        let mut obj = ScriptControllers {
            object_id,
            item_id,
            ignore_controls: CONTROL_ZERO,
            event_controls: CONTROL_ZERO,
        };
        if pass_on == 0 && accept == 0 {
            self.ignored_controls |= controls;
            obj.ignore_controls = controls;
        }
        if pass_on == 0 && accept == 1 {
            self.ignored_controls |= controls;
            obj.ignore_controls = controls;
            obj.event_controls = controls;
        }
        if pass_on == 1 && accept == 1 {
            // The pin clears the whole word, not this registration's bits
            // (6487): a pass-on registration takes the movement away from
            // every other script's ignore too.
            self.ignored_controls = CONTROL_ZERO;
            obj.event_controls = controls;
            obj.ignore_controls = CONTROL_ZERO;
        }
        let mut released = false;
        if pass_on == 1 && accept == 0 {
            self.ignored_controls &= !controls;
            if let Some(position) = self.registrations.iter().position(|(id, _)| *id == item_id) {
                self.registrations.remove(position);
                released = true;
            }
        } else {
            // `AddScriptToControlNotifications` (6514-6527): a re-registration
            // of a live key replaces the value in place, as the dictionary's
            // indexer does, and keeps its enumeration place.
            match self.registrations.iter_mut().find(|(id, _)| *id == item_id) {
                Some((_, held)) => *held = obj,
                None => self.registrations.push((item_id, obj)),
            }
        }
        released
    }

    /// `UnRegisterControlEventsToScript`'s state half (6651-6677): the
    /// removal, the `IgnoredControls` recomputation as the union of what is
    /// left, and the removed registration's `eventControls` — the word the
    /// pin's two `SendTakeControls` packets carry (6662-6663), which the
    /// caller sends. `None` when no registration holds the item: the pin
    /// raises nothing and changes nothing (6657-6674).
    pub(crate) fn unregister(&mut self, item: Uuid) -> Option<u32> {
        let position = self.registrations.iter().position(|(id, _)| *id == item)?;
        let (_, removed) = self.registrations.remove(position);
        self.ignored_controls = CONTROL_ZERO;
        for (_, held) in &self.registrations {
            self.ignored_controls |= held.ignore_controls;
        }
        Some(removed.event_controls)
    }

    /// `TakeAllScriptControls` (6623-6634): the state half of the two callers
    /// that drop every registration at once — `HandleForceReleaseControls`
    /// (6560, the viewer's Release Keys) and `ClearControls` (6600, a crossing
    /// or a stand-up). `None` when the dictionary is empty, which is the pin's
    /// `null` at 6629-6630 and what makes both callers raise nothing; otherwise
    /// the item ids in the dictionary's enumeration order, copied out before
    /// the `Clear()` at 6634.
    ///
    /// It sends no packet and raises no event. The two `SendTakeControls` legs
    /// and the `TriggerScriptControlsReleased` belong to
    /// `UnRegisterControlEventsToScript` (6662-6674), which this does not run,
    /// and `IgnoredControls = CONTROL_ZERO` is written by the caller before it,
    /// as both call sites do (6559-6560 and 6599-6600) — the pin's own method touches
    /// only the dictionary.
    pub(crate) fn take_all(&mut self) -> Option<Vec<Uuid>> {
        if self.registrations.is_empty() {
            return None;
        }
        let released: Vec<Uuid> = self.registrations.iter().map(|(item, _)| *item).collect();
        self.registrations.clear();
        Some(released)
    }

    /// `SendControlsToScripts`'s whole body (6679-6741) except the posts:
    /// the early return over an empty dictionary, the control words, the
    /// pin's skip condition, the per-registration held and change words and
    /// the `LastCommands` write. The empty dictionary returns an empty
    /// vector and leaves `LastCommands` alone, as the pin's `return` at
    /// 6685 does; the posts ride the events the caller receives.
    ///
    /// The pin's `MouseDown` write at 6739 has no counterpart: the field is
    /// private and no read of it exists in the pin (docs/found/Q475.md).
    pub(crate) fn control_update(&mut self, flags: u32) -> Vec<ControlEvent> {
        if self.registrations.is_empty() {
            return Vec::new();
        }
        let allflags = self.control_words(flags);
        let mut events = Vec::new();
        // The pin's own condition, verbatim (6709): `allflags != ZERO ||
        // allflags != LastCommands` is false only when both words are zero,
        // so the loop runs for every other pair — the comment above it calls
        // it an optimization, and it skips exactly one case.
        if allflags != CONTROL_ZERO || allflags != self.last_commands {
            for (item, held) in &self.registrations {
                let eventcnt = held.event_controls;
                // The three words of 6717-6719, in the pin's names.
                let local_held = allflags & eventcnt;
                let local_last = self.last_commands & eventcnt;
                let local_change = local_held ^ local_last;
                if local_held != CONTROL_ZERO || local_change != CONTROL_ZERO {
                    events.push(ControlEvent {
                        item: *item,
                        held: local_held,
                        changed: local_change,
                    });
                }
            }
        }
        self.last_commands = allflags;
        events
    }

    /// The `allflags` word `SendControlsToScripts` computes (6688-6707): the
    /// button-up reset, the nudge fold-down, the direction bits, the two
    /// button-down bits and the yaw pair, over the last mouse state when the
    /// update carries no flags at all.
    fn control_words(&self, flags: u32) -> u32 {
        let mut allflags;
        if flags != 0 {
            if flags & (crate::motion::CONTROL_LBUTTON_UP | crate::motion::CONTROL_ML_LBUTTON_UP)
                != 0
            {
                allflags = CONTROL_ZERO;
            } else {
                // recover last state of mouse (6695-6696)
                allflags = self.last_commands & (CONTROL_ML_LBUTTON | CONTROL_LBUTTON);
            }
            allflags |= (flags & crate::motion::NUDGE_MASK) >> 19;
            allflags |= flags & crate::motion::NORM_MASK;
            if flags & crate::motion::CONTROL_ML_LBUTTON_DOWN != 0 {
                allflags |= CONTROL_ML_LBUTTON;
            }
            if flags & crate::motion::CONTROL_LBUTTON_DOWN != 0 {
                allflags |= CONTROL_LBUTTON;
            }
            if flags & crate::motion::CONTROL_YAW_NEG != 0 {
                allflags |= CONTROL_ROT_RIGHT;
            }
            if flags & crate::motion::CONTROL_YAW_POS != 0 {
                allflags |= CONTROL_ROT_LEFT;
            }
        } else {
            // recover last state of mouse (6706-6707)
            allflags = self.last_commands & (CONTROL_ML_LBUTTON | CONTROL_LBUTTON);
        }
        allflags
    }
}

/// `RemoveIgnoredControls` (6743-6765): the movement filter `HandleAgentUpdate`
/// runs over the update's flags before the movement half reads them (2847),
/// with the pin's own two early returns.
///
/// The four special-case legs at 6755-6764 are dead in the pin and stay dead
/// here, verbatim: `ignored &= CONTROL_FLAG_NORM_MASK` (6751) keeps only the
/// six direction bits, and the shift-up at 6752 adds only their nudge
/// copies, so bits 8, 9, 28 and 30 — the rot pair and the two button words
/// the legs test — can never survive the mask. The pin records its own doubt
/// beside the ignore union at 5392 ("this is not correct, aparently only
/// last applied should count"); the legs are ported as the pin writes them,
/// and `docs/found/Q475.md` carries the reading.
pub(crate) fn remove_ignored_controls(flags: u32, ignored: u32) -> u32 {
    if flags == 0 {
        return flags;
    }
    if ignored == CONTROL_ZERO {
        return flags;
    }
    let mut ignored = ignored & crate::motion::NORM_MASK;
    ignored |= ignored << 19;
    let mut flags = flags & !ignored;
    if ignored & CONTROL_ROT_LEFT != 0 {
        flags &= !crate::motion::CONTROL_YAW_NEG;
    }
    if ignored & CONTROL_ROT_RIGHT != 0 {
        flags &= !crate::motion::CONTROL_YAW_POS;
    }
    if ignored & CONTROL_ML_LBUTTON != 0 {
        flags &= !crate::motion::CONTROL_ML_LBUTTON_DOWN;
    }
    if ignored & CONTROL_LBUTTON != 0 {
        flags &= !(crate::motion::CONTROL_LBUTTON_UP | crate::motion::CONTROL_LBUTTON_DOWN);
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group() -> Uuid {
        Uuid::from_u128(0x475)
    }

    fn item(n: u128) -> Uuid {
        Uuid::from_u128(0x475_0000_0000_0000_0000_0000_0000_0000 | n)
    }

    /// The four `pass_on`/`accept` legs of 6474-6503, over a fresh state and
    /// over a second registration of another item.
    #[test]
    fn the_four_take_legs_write_the_words_the_pin_writes() {
        // (0, 0): ignore only — the movement stops, the events do not.
        let mut state = ControlState::default();
        assert!(!state.register(0x0000_0101, 0, 0, group(), item(1)));
        assert_eq!(state.ignored_controls, 0x0000_0101);
        assert_eq!(
            state.registrations()[0].1,
            ScriptControllers {
                object_id: group(),
                item_id: item(1),
                ignore_controls: 0x0000_0101,
                event_controls: CONTROL_ZERO,
            }
        );

        // (0, 1): ignore and event, the wiki's default take.
        let mut state = ControlState::default();
        assert!(!state.register(0x0000_0101, 1, 0, group(), item(1)));
        assert_eq!(state.ignored_controls, 0x0000_0101);
        assert_eq!(state.registrations()[0].1.ignore_controls, 0x0000_0101);
        assert_eq!(state.registrations()[0].1.event_controls, 0x0000_0101);

        // (1, 1): the event only, and the whole ignore word goes.
        let mut state = ControlState::default();
        state.register(0x0000_0001, 1, 0, group(), item(1));
        assert_eq!(state.ignored_controls, 0x0000_0001);
        assert!(!state.register(0x0000_0100, 1, 1, group(), item(2)));
        assert_eq!(
            state.ignored_controls, CONTROL_ZERO,
            "the pass-on-with-accept leg clears the whole word (6487)"
        );
        assert_eq!(state.registrations()[1].1.event_controls, 0x0000_0100);
        assert_eq!(state.registrations()[1].1.ignore_controls, CONTROL_ZERO);
        assert_eq!(
            state.registrations()[0].1.ignore_controls,
            0x0000_0001,
            "the first registration keeps its own words"
        );

        // (1, 0) over a live registration: the release leg.
        let mut state = ControlState::default();
        state.register(0x0000_0011, 1, 0, group(), item(1));
        assert_eq!(state.ignored_controls, 0x0000_0011);
        assert!(
            state.register(0x0000_0011, 0, 1, group(), item(1)),
            "the pass-on-without-accept take of a live item releases it (6492-6500)"
        );
        assert!(state.registrations.is_empty());
        assert_eq!(state.ignored_controls, CONTROL_ZERO);

        // (1, 0) over no registration: nothing released, nothing added.
        let mut state = ControlState::default();
        assert!(!state.register(0x0000_0011, 0, 1, group(), item(1)));
        assert!(state.registrations.is_empty());
        assert_eq!(state.ignored_controls, CONTROL_ZERO);

        // Words outside 0 and 1 take neither ignore leg and the removal leg
        // needs its two exact values: the entry is added with empty words.
        let mut state = ControlState::default();
        assert!(!state.register(0x0000_0011, 2, 0, group(), item(1)));
        assert_eq!(state.ignored_controls, CONTROL_ZERO);
        assert_eq!(state.registrations()[0].1.event_controls, CONTROL_ZERO);
        assert_eq!(state.registrations()[0].1.ignore_controls, CONTROL_ZERO);
    }

    /// The dictionary's enumeration order: a re-registration keeps its place
    /// and a new item goes behind, as the indexer and the add do (6514-6527).
    /// The re-take replaces both words, so item 1 first takes with `accept 1`
    /// and leaves a non-zero `event_controls` behind: a re-take that failed to
    /// replace the word would leave it at 1, and the separate assertions below
    /// — not an OR of the two words, which 8 alone satisfies whether the event
    /// word is 0, 8 or any subset — are what sees it.
    #[test]
    fn the_registrations_keep_the_pins_enumeration_order() {
        let mut state = ControlState::default();
        state.register(1, 1, 0, group(), item(1));
        state.register(2, 0, 0, group(), item(2));
        state.register(4, 0, 0, group(), item(3));
        state.register(8, 0, 0, group(), item(1));
        let order: Vec<u128> = state
            .registrations()
            .iter()
            .map(|(id, _)| id.as_u128() & 0xffff)
            .collect();
        assert_eq!(order, vec![1, 2, 3], "the re-take kept item 1's place");
        assert_eq!(
            state.registrations()[0].1.ignore_controls,
            8,
            "the accept 0 / pass_on 0 re-take replaces the ignore word with 0x0000_0008"
        );
        assert_eq!(
            state.registrations()[0].1.event_controls,
            CONTROL_ZERO,
            "the accept 0 / pass_on 0 re-take clears the event word the first (accept 1) take left at 1"
        );
    }

    /// `UnRegisterControlEventsToScript`'s state half (6657-6674): the
    /// removed word, the union recomputation and the absent item's silence.
    #[test]
    fn the_unregister_recomputes_the_ignore_union() {
        let mut state = ControlState::default();
        state.register(0x0000_0001, 1, 0, group(), item(1));
        state.register(0x0000_0002, 1, 0, group(), item(2));
        assert_eq!(state.ignored_controls, 0x0000_0003);
        assert_eq!(state.unregister(item(1)), Some(0x0000_0001));
        assert_eq!(
            state.ignored_controls, 0x0000_0002,
            "the union of what is left"
        );
        assert_eq!(state.unregister(item(2)), Some(0x0000_0002));
        assert_eq!(state.ignored_controls, CONTROL_ZERO);
        assert_eq!(
            state.unregister(item(1)),
            None,
            "the absent item answers nothing"
        );
        assert!(!state.has_script_controls(item(1)));
    }

    /// The `allflags` mapping (6688-6707), leg by leg, with the pin's own
    /// mask constants: the direction bits ride over unchanged, the nudge
    /// bits fold down by 19, the yaw pair maps to the rot words crossed over
    /// the pin's reading (YAW_NEG to ROT_RIGHT, YAW_POS to ROT_LEFT,
    /// 6699-6706), and the two button-down bits map onto their words.
    #[test]
    fn the_control_words_map_the_pins_legs() {
        let mut state = ControlState::default();
        state.register(0xffff_ffff, 1, 0, group(), item(1));

        // The nudge fold-down: NUDGE_AT_POS (1<<19) answers CONTROL_FWD, and
        // the whole nudge band answers the direction band.
        let words = state.control_words(crate::motion::CONTROL_NUDGE_AT_POS);
        assert_eq!(
            words & (CONTROL_FWD | CONTROL_BACK | CONTROL_LEFT),
            CONTROL_FWD
        );
        let nudges: u32 = crate::motion::CONTROL_NUDGE_AT_POS
            | crate::motion::CONTROL_NUDGE_AT_NEG
            | crate::motion::CONTROL_NUDGE_LEFT_POS
            | crate::motion::CONTROL_NUDGE_LEFT_NEG
            | crate::motion::CONTROL_NUDGE_UP_POS
            | crate::motion::CONTROL_NUDGE_UP_NEG;
        let words = state.control_words(nudges);
        assert_eq!(
            words
                & (CONTROL_FWD
                    | CONTROL_BACK
                    | CONTROL_LEFT
                    | CONTROL_RIGHT
                    | CONTROL_UP
                    | CONTROL_DOWN),
            CONTROL_FWD | CONTROL_BACK | CONTROL_LEFT | CONTROL_RIGHT | CONTROL_UP | CONTROL_DOWN,
            "the nudge band folds onto the six direction bits"
        );

        // The yaw pair, crossed over the pin's reading.
        let words = state.control_words(crate::motion::CONTROL_YAW_NEG);
        assert_eq!(
            words & (CONTROL_ROT_RIGHT | CONTROL_ROT_LEFT),
            CONTROL_ROT_RIGHT
        );
        let words = state.control_words(crate::motion::CONTROL_YAW_POS);
        assert_eq!(
            words & (CONTROL_ROT_RIGHT | CONTROL_ROT_LEFT),
            CONTROL_ROT_LEFT
        );

        // The two button-down bits.
        let words = state.control_words(crate::motion::CONTROL_LBUTTON_DOWN);
        assert_eq!(words & CONTROL_LBUTTON, CONTROL_LBUTTON);
        let words = state.control_words(crate::motion::CONTROL_ML_LBUTTON_DOWN);
        assert_eq!(words & CONTROL_ML_LBUTTON, CONTROL_ML_LBUTTON);

        // The direction band rides over.
        let words = state.control_words(
            crate::motion::CONTROL_AT_POS
                | crate::motion::CONTROL_AT_NEG
                | crate::motion::CONTROL_LEFT_POS
                | crate::motion::CONTROL_LEFT_NEG
                | crate::motion::CONTROL_UP_POS
                | crate::motion::CONTROL_UP_NEG,
        );
        assert_eq!(
            words
                & (CONTROL_FWD
                    | CONTROL_BACK
                    | CONTROL_LEFT
                    | CONTROL_RIGHT
                    | CONTROL_UP
                    | CONTROL_DOWN),
            CONTROL_FWD | CONTROL_BACK | CONTROL_LEFT | CONTROL_RIGHT | CONTROL_UP | CONTROL_DOWN
        );
    }

    /// The button-up reset and the mouse-state recovery (6690-6696 and
    /// 6706-6707): an update carrying either button-up bit answers the zero
    /// base before the legs OR over it, and an update with no flags at all
    /// answers the last mouse words alone.
    #[test]
    fn the_button_up_reset_and_the_zero_update_recover_the_mouse() {
        let mut state = ControlState::default();
        state.register(0xffff_ffff, 1, 0, group(), item(1));
        // A held left button, as the last cycle left it.
        state.last_commands = CONTROL_LBUTTON | CONTROL_FWD;

        // The zero update recovers the last mouse state only: the direction
        // word does not ride over, the button does.
        let words = state.control_words(0);
        assert_eq!(
            words, CONTROL_LBUTTON,
            "the zero update answers the last mouse words"
        );

        // A held button with a direction bit: the button rides over from the
        // last state and the direction from the flags.
        let words = state.control_words(crate::motion::CONTROL_AT_POS);
        assert_eq!(words & CONTROL_LBUTTON, CONTROL_LBUTTON);
        assert_eq!(words & CONTROL_FWD, CONTROL_FWD);

        // The button-up bit resets the base to zero: the last mouse words do
        // not ride over.
        let words = state.control_words(crate::motion::CONTROL_LBUTTON_UP);
        assert_eq!(words & CONTROL_LBUTTON, CONTROL_ZERO);
        let words = state.control_words(crate::motion::CONTROL_ML_LBUTTON_UP);
        assert_eq!(words & CONTROL_LBUTTON, CONTROL_ZERO);
    }

    /// The per-registration gate (6711-6728): an event rides only for a
    /// registration whose mask holds something held or something changed,
    /// the words are the masked ones, and `LastCommands` moves to the update's
    /// words whether or not anything posted.
    #[test]
    fn the_events_carry_only_what_each_registrations_mask_holds() {
        let mut state = ControlState::default();
        // One registration hears the forward bit; the other the left bit.
        state.register(CONTROL_FWD, 1, 0, group(), item(1));
        state.register(CONTROL_LEFT, 1, 0, group(), item(2));

        let events = state.control_update(crate::motion::CONTROL_AT_POS);
        assert_eq!(
            events,
            vec![ControlEvent {
                item: item(1),
                held: CONTROL_FWD,
                changed: CONTROL_FWD,
            }],
            "only the forward registration hears the forward bit"
        );
        assert_eq!(state.last_commands & CONTROL_FWD, CONTROL_FWD);

        // The same bit held again: nothing changed, nothing held new — but
        // the mask holds it, so `localHeld != 0` still posts.
        let events = state.control_update(crate::motion::CONTROL_AT_POS);
        assert_eq!(
            events,
            vec![ControlEvent {
                item: item(1),
                held: CONTROL_FWD,
                changed: CONTROL_ZERO,
            }],
            "a held bit with no edge still posts, as 6722 gates"
        );

        // The release: held zero, changed set.
        let events = state.control_update(0);
        assert_eq!(
            events,
            vec![ControlEvent {
                item: item(1),
                held: CONTROL_ZERO,
                changed: CONTROL_FWD,
            }],
            "the release posts the changed word with a zero held"
        );

        // The empty dictionary answers nothing and moves no word (6683-6686).
        let mut empty = ControlState {
            last_commands: 0x55,
            ..Default::default()
        };
        assert!(
            empty
                .control_update(crate::motion::CONTROL_AT_POS)
                .is_empty()
        );
        assert_eq!(
            empty.last_commands, 0x55,
            "the empty state's word does not move"
        );
    }

    /// The skip condition (6709), read off its one false case: both words
    /// zero posts nothing, every other pair posts what the masks hold.
    #[test]
    fn the_skip_condition_skips_only_the_all_zero_pair() {
        let mut state = ControlState::default();
        state.register(CONTROL_FWD, 1, 0, group(), item(1));
        // The zero update over a zero last state: both words zero, the loop
        // is skipped — and no event posts even though the mask would hold.
        let events = state.control_update(0);
        assert!(
            events.is_empty(),
            "the pin skips the loop when both words are zero"
        );
        // The same update after a held forward: the last state is non-zero,
        // the release posts.
        state.control_update(crate::motion::CONTROL_AT_POS);
        let events = state.control_update(0);
        assert_eq!(events.len(), 1);
    }

    /// `RemoveIgnoredControls` (6743-6765): the two early returns, the
    /// direction and nudge bits the filter clears, and the four dead legs
    /// read off the mask — a rot or button word in the ignore leaves the
    /// flags alone, as the pin's mask leaves them (docs/found/Q475.md).
    #[test]
    fn the_ignored_filter_clears_the_direction_bits_only() {
        let flags = crate::motion::CONTROL_AT_POS
            | crate::motion::CONTROL_AT_NEG
            | crate::motion::CONTROL_NUDGE_AT_POS
            | crate::motion::CONTROL_YAW_POS
            | crate::motion::CONTROL_LBUTTON_DOWN;
        assert_eq!(remove_ignored_controls(flags, 0), flags, "the empty ignore");
        assert_eq!(remove_ignored_controls(0, 1), 0, "the zero flags");
        let filtered = remove_ignored_controls(flags, CONTROL_FWD);
        assert_eq!(
            filtered,
            crate::motion::CONTROL_AT_NEG
                | crate::motion::CONTROL_YAW_POS
                | crate::motion::CONTROL_LBUTTON_DOWN,
            "the forward direction and its nudge bit go"
        );
        // The dead legs, read off the mask: the rot and button words never
        // survive `ignored &= NORM_MASK`, so they clear nothing.
        assert_eq!(
            remove_ignored_controls(flags, CONTROL_ROT_LEFT),
            flags,
            "the rot leg is dead in the pin: bit 8 never survives the mask"
        );
        assert_eq!(
            remove_ignored_controls(flags, CONTROL_ROT_RIGHT),
            flags,
            "the rot leg is dead in the pin: bit 9 never survives the mask"
        );
        assert_eq!(
            remove_ignored_controls(flags, CONTROL_LBUTTON),
            flags,
            "the button leg is dead in the pin: bit 28 never survives the mask"
        );
        assert_eq!(
            remove_ignored_controls(flags, CONTROL_ML_LBUTTON),
            flags,
            "the button leg is dead in the pin: bit 30 never survives the mask"
        );
    }

    /// The pin's own doubt at 5392 recorded as a test: the ignore word is a
    /// union over the registrations, and the pass-on-with-accept leg clears
    /// the whole word, so the last writer decides — the filter follows
    /// whatever the union reads at the update.
    #[test]
    fn the_ignore_word_is_the_union_the_registrations_leave() {
        let mut state = ControlState::default();
        state.register(CONTROL_FWD, 1, 0, group(), item(1));
        state.register(CONTROL_BACK, 1, 0, group(), item(2));
        assert_eq!(state.ignored_controls, CONTROL_FWD | CONTROL_BACK);
        let flags = crate::motion::CONTROL_AT_POS | crate::motion::CONTROL_AT_NEG;
        assert_eq!(
            remove_ignored_controls(flags, state.ignored_controls),
            0,
            "both registrations' bits filter the movement"
        );
        state.unregister(item(1));
        assert_eq!(
            remove_ignored_controls(flags, state.ignored_controls),
            crate::motion::CONTROL_AT_POS,
            "the released registration's bit stops filtering"
        );
    }
}
