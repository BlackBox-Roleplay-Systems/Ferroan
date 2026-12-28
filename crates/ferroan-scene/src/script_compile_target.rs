// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework/ScriptCompileTarget.cs
//     (the `ScriptCompileTarget` enum 12–28, `SubtypeMask` 41–42,
//      `LslOnLuauFlag` 44–50 and `FromFlags` 148–153)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The C# source is not copied: the enum, the two constants and the one reader
// below are new Ferroan code under MIT that follows the pin, and the ported part
// stays under the Mozilla Public License, v. 2.0, which applies file by file
// (docs/PORTING.md). None of the pin's other members is ported, because none has
// a caller here. `ForViewer` (58), `ViewerRuntime` (69), `RegionOnlyFlags` (75),
// `CarriesChoice` (81), `ApplySaveTarget` (99), `Parse` (123), `ToViewerValue`
// (136) and `WithTarget` (156) all serve the script-upload capability that names
// a target at save time and writes it back, and Ferroan parses no such field;
// `ScriptEngineChoices` (187–262) serves the
// engine half of the running-state event, which Ferroan's seed flags cannot ask
// for and `frame/scene_script_control.rs` records.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The compile target a script item's flags keep (Q846's review FIX 2).
//!
//! `Scene.GetScriptCompileTarget` (`Scene.Inventory.cs` 271–275 at Pin10) reads
//! the target off a task-inventory item's flags, and `SendScriptRunningReply`
//! (`LLClientView.cs` 3694–3695) hands it to the running-state answer, which the
//! event form carries as `Mono`, `Luau` and `LuauLanguage`
//! (`EventQueueGetHandlers.cs` 417–426). [`ScriptCompileTarget::from_flags`] is
//! the pin's one reader of those flags (`ScriptCompileTarget.cs` 148–153): the
//! Lua subtype — 1 in the low byte — is [`ScriptCompileTarget::Luau`], the
//! [`LSL_ON_LUAU_FLAG`] bit is [`ScriptCompileTarget::LslOnLuau`], the subtype
//! wins when both are set, and anything else is
//! [`ScriptCompileTarget::Unspecified`], which the event spells `Mono`.
//!
//! A Ferroan item's flags reach this the way the pin's do: stored with the task
//! inventory item (`objects.rs`'s `flags`) and read here and nowhere else for a
//! running-state answer. Ferroan rez's and rezzes one script target — SLua — and
//! writes no Luau subtype and no [`LSL_ON_LUAU_FLAG`] bit, so every item this
//! crate answers today takes the [`ScriptCompileTarget::Unspecified`] arm. The
//! other two arms are ported because the pin's reader has them and because the
//! flags are stored, saved and copied like every other item field: an item that
//! arrived from an OAR or an IAR carrying one reads back as the pin reads it.

/// The compile target a viewer's script editor asked for when it saved a script,
/// kept in the item's flags.
///
/// The pin's enum is `: byte` with `Unspecified = 0`, `Luau = 1` and
/// `LslOnLuau = 2` (`ScriptCompileTarget.cs` 18–28), and the first two numbers
/// are load-bearing: `Luau`'s is the value Second Life's viewer uses as a script
/// item's subtype for Lua, so [`ScriptCompileTarget::from_flags`] compares the
/// item's low byte against it. `LslOnLuau`'s 2 is not a flag value — the flag is
/// [`LSL_ON_LUAU_FLAG`] — and nothing here reads it back out of the number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScriptCompileTarget {
    /// "mono", "lsl2", a missing value, or a value not understood.
    #[default]
    Unspecified,
    /// "luau": a script written in Lua.
    Luau,
    /// "lsl-luau": a script written in LSL that runs on the Luau virtual
    /// machine. Its flag value is [`LSL_ON_LUAU_FLAG`], not this number.
    LslOnLuau,
}

/// The bits of an item's flags that hold the subtype (`SubtypeMask`, 42).
pub const SUBTYPE_MASK: u32 = 0xff;

/// The flag bit that marks a script as "LSL on Lua" (`LslOnLuauFlag`, 50). A
/// script carrying it keeps the subtype of an LSL script, so the low byte stays
/// 0. Second Life's viewer defines nothing at this bit: its item flags are the
/// subtype byte, bits 8 and 12 (permission slam), bits 16 to 20 (permission
/// overwrite), bit 21 (multiple items) and bit 30 (shared single reference), and
/// the region never tells a viewer this bit.
pub const LSL_ON_LUAU_FLAG: u32 = 0x0100_0000;

impl ScriptCompileTarget {
    /// The target an item's flags keep (`FromFlags`, 148–153).
    ///
    /// The Lua subtype wins over the [`LSL_ON_LUAU_FLAG`] bit when both are set,
    /// as the pin's two returns order them. Every other bit of `flags` is
    /// ignored, the saved engine's three bits among them: this reader answers
    /// the Lua target alone.
    pub fn from_flags(flags: u32) -> Self {
        if flags & SUBTYPE_MASK == Self::Luau as u32 {
            return Self::Luau;
        }
        if flags & LSL_ON_LUAU_FLAG != 0 {
            return Self::LslOnLuau;
        }
        Self::Unspecified
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four arms the pin's doc states (143–147), each on a flag word the
    /// doc's own rule produces: the low byte alone for the subtype, the bit
    /// alone for "LSL on Lua", both for the tie the doc says the subtype wins,
    /// and neither for everything else. The last row is the one Ferroan's own
    /// items land on, with the permission bits a viewer's item flags carry set
    /// around it — 46–48 names bits 8, 12, 16–20, 21 and 30, and `0x4021_1500`
    /// is bits 8, 10, 12, 16, 21 and 30 — so a reader that masked the wrong
    /// word would still answer `Unspecified` here and would not answer `Luau`
    /// for row one.
    #[test]
    fn the_target_reads_off_the_low_byte_and_the_one_flag_bit() {
        for (flags, want) in [
            (0x0000_0000, ScriptCompileTarget::Unspecified),
            (0x0000_0001, ScriptCompileTarget::Luau),
            (0x0100_0000, ScriptCompileTarget::LslOnLuau),
            (0x0100_0001, ScriptCompileTarget::Luau),
            (0x4021_1500, ScriptCompileTarget::Unspecified),
        ] {
            assert_eq!(
                ScriptCompileTarget::from_flags(flags),
                want,
                "flags {flags:#010x}"
            );
        }
    }

    /// The subtype byte is 8 bits wide and the flag bit sits at 24, so a subtype
    /// above 1 and the flag bit together are not the tie above: the low byte
    /// says "not Lua" and the flag says "LSL on Lua".
    #[test]
    fn a_subtype_above_one_with_the_flag_bit_reads_lsl_on_luau() {
        assert_eq!(
            ScriptCompileTarget::from_flags(0x0100_0002),
            ScriptCompileTarget::LslOnLuau
        );
        assert_eq!(
            ScriptCompileTarget::from_flags(0x0100_00ff),
            ScriptCompileTarget::LslOnLuau
        );
    }

    /// The default is the arm every Ferroan item takes today, so a reader that
    /// forgot to name one would compile and answer the wrong thing.
    #[test]
    fn the_default_is_the_arm_a_plain_item_takes() {
        assert_eq!(
            ScriptCompileTarget::default(),
            ScriptCompileTarget::Unspecified
        );
        assert_eq!(
            ScriptCompileTarget::from_flags(0),
            ScriptCompileTarget::default()
        );
    }
}
