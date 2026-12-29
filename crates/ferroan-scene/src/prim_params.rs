// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright
//     notice, this list of conditions and the following disclaimer in the
//     documentation and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs (SetPrimParams 7801-7854,
//     SetPrimRule 7871 with the Q501 rule cases at 7983 (PRIM_SIZE), 7996
//     (PRIM_ROT_LOCAL), 8005 (PRIM_POSITION/PRIM_POS_LOCAL), 8034
//     (PRIM_ROTATION), 8047 (PRIM_TEXT), 8488 (PRIM_NAME) and 8496
//     (PRIM_DESC); GetPrimParams 8573-8615; the per-part getter walk
//     GetPrimParams 9034-9406; PrimParamRules 22481-22545; CapPrimName
//     1821-1825; ShoutError 658-663; the five ll bodies 7009-7040)
//   Source/Phlox.ScriptEngine/SlConst.cs (the PRIM_*, IW_PRIM_* and
//     PRIM_TYPE_* rule codes — following, not copied)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the seated-avatar branches (SetSitterPrimRule 8532-8564,
//   GetSitterPrimParams 8643 onward) walk an empty sitter list — Ferroan
//   carries no sit order, no sitter link numbers and no script-writable
//   sitter pose, and docs/found/Q501.md records the gap; the pin's
//   LogUnimplementedPrimRule (7859-7865) is a server-log line only and has
//   no counterpart here; the .NET element conversions the rule bodies run
//   (`object.ToString()`, `Convert.ToDouble`, `Convert.ToInt32`) reach the
//   ferroan-scripting parsers Q506's rules already carry, measured against
//   the pin's assemblies on this host; and the per-rule reads and writes
//   live in the frame's handlers over the stored scene's own paths, as the
//   Q497 pose handlers do.
// SPDX-License-Identifier: MIT

//! The prim-params rule walk (Q501, the P4.G12.7a row): the one table and the
//! two walks the five `llSetPrimitiveParams` / `llGetPrimitiveParams` family
//! functions share, ported from the pin's `PrimParamRules` and its setter and
//! getter walks.
//!
//! The split follows the pin's own: the walks and the value-count tables are
//! here, pure over the marshalled list; the per-rule reads and writes are the
//! frame's handlers over the stored scene's paths, as Q497's pose handlers and
//! Q499's colour handlers are. A rule the frame does not act on is skipped
//! whole — the pin's `SetPrimRule` answers false for it and the walk logs the
//! skip to the server log once per script (`LogUnimplementedPrimRule`,
//! 7859-7865), a line no recording sees and Ferroan does not carry.
//!
//! The seated-avatar branches the pin walks after the prims (`SetSitterPrimRule`
//! 8532-8564 on the setter, `GetSitterPrimParams` 8643 onward on the getter,
//! `GetLinkSitters` 7090 for the resolution) walk an empty list here: Ferroan's
//! scenes hold no seated avatar the walk could resolve, carry no sitter link
//! numbers and no script-writable sitter pose. docs/found/Q501.md records the
//! gap and what closing it would take.

use std::collections::HashSet;

use ferroan_scripting::{
    ListValue, charge_answer_items, convert_to_double, float_text, try_parse_double,
};
use uuid::Uuid;

// ── The rule codes (SlConst.cs at Pin10) ─────────────────────────────────────
//
// The walk reads a rule by its count whether or not the frame acts on it, so
// the codes the count tables name all live here even where the frame's switch
// does not: a rule the table knows and the frame skips is skipped whole, and
// the rules after it still apply.

pub(crate) const PRIM_MATERIAL: i32 = 2;
pub(crate) const PRIM_PHYSICS: i32 = 3;
pub(crate) const PRIM_TEMP_ON_REZ: i32 = 4;
pub(crate) const PRIM_PHANTOM: i32 = 5;
pub(crate) const PRIM_POSITION: i32 = 6;
pub(crate) const PRIM_SIZE: i32 = 7;
pub(crate) const PRIM_ROTATION: i32 = 8;
pub(crate) const PRIM_TYPE: i32 = 9;
pub(crate) const PRIM_TEXTURE: i32 = 17;
pub(crate) const PRIM_COLOR: i32 = 18;
pub(crate) const PRIM_BUMP_SHINY: i32 = 19;
pub(crate) const PRIM_FULLBRIGHT: i32 = 20;
pub(crate) const PRIM_FLEXIBLE: i32 = 21;
pub(crate) const PRIM_TEXGEN: i32 = 22;
pub(crate) const PRIM_POINT_LIGHT: i32 = 23;
pub(crate) const PRIM_CAST_SHADOWS: i32 = 24;
pub(crate) const PRIM_GLOW: i32 = 25;
pub(crate) const PRIM_TEXT: i32 = 26;
pub(crate) const PRIM_NAME: i32 = 27;
pub(crate) const PRIM_DESC: i32 = 28;
pub(crate) const PRIM_ROT_LOCAL: i32 = 29;
pub(crate) const PRIM_PHYSICS_SHAPE_TYPE: i32 = 30;
pub(crate) const PRIM_PHYSICS_MATERIAL: i32 = 31;
pub(crate) const PRIM_OMEGA: i32 = 32;
pub(crate) const PRIM_POS_LOCAL: i32 = 33;
pub(crate) const PRIM_LINK_TARGET: i32 = 34;
pub(crate) const PRIM_SLICE: i32 = 35;
pub(crate) const PRIM_SPECULAR: i32 = 36;
pub(crate) const PRIM_NORMAL: i32 = 37;
pub(crate) const PRIM_ALPHA_MODE: i32 = 38;
pub(crate) const PRIM_ALLOW_UNSIT: i32 = 39;
pub(crate) const PRIM_SCRIPTED_SIT_ONLY: i32 = 40;
pub(crate) const PRIM_SIT_TARGET: i32 = 41;
pub(crate) const PRIM_PROJECTOR: i32 = 42;
pub(crate) const PRIM_CLICK_ACTION: i32 = 43;
pub(crate) const PRIM_REFLECTION_PROBE: i32 = 44;
pub(crate) const PRIM_GLTF_NORMAL: i32 = 45;
pub(crate) const PRIM_GLTF_EMISSIVE: i32 = 46;
pub(crate) const PRIM_GLTF_METALLIC_ROUGHNESS: i32 = 47;
pub(crate) const PRIM_GLTF_BASE_COLOR: i32 = 48;
pub(crate) const PRIM_RENDER_MATERIAL: i32 = 49;
pub(crate) const PRIM_SIT_FLAGS: i32 = 50;
pub(crate) const PRIM_DAMAGE: i32 = 51;
pub(crate) const PRIM_HEALTH: i32 = 52;
pub(crate) const PRIM_COLLISION_SOUND: i32 = 53;
pub(crate) const IW_PRIM_ALPHA: i32 = 11001;
pub(crate) const IW_PRIM_PROJECTOR: i32 = 11100;
pub(crate) const IW_PRIM_PROJECTOR_ENABLED: i32 = 11101;
pub(crate) const IW_PRIM_PROJECTOR_TEXTURE: i32 = 11102;
pub(crate) const IW_PRIM_PROJECTOR_FOV: i32 = 11103;
pub(crate) const IW_PRIM_PROJECTOR_FOCUS: i32 = 11104;
pub(crate) const IW_PRIM_PROJECTOR_AMBIENCE: i32 = 11105;

/// `PRIM_TYPE_BOX` (SlConst.cs 295): the shape code `PRIM_TYPE`'s rule length
/// reads for its `TypeValueCount`.
pub(crate) const PRIM_TYPE_BOX: i32 = 0;
pub(crate) const PRIM_TYPE_CYLINDER: i32 = 1;
pub(crate) const PRIM_TYPE_PRISM: i32 = 2;
pub(crate) const PRIM_TYPE_SPHERE: i32 = 3;
pub(crate) const PRIM_TYPE_TORUS: i32 = 4;
pub(crate) const PRIM_TYPE_TUBE: i32 = 5;
pub(crate) const PRIM_TYPE_RING: i32 = 6;
pub(crate) const PRIM_TYPE_SCULPT: i32 = 7;

// ── The one count table (PrimParamRules, LSLSystemAPI.cs 22481-22545) ───────

/// `SetValueCount` (22489-22513): the values a rule takes after its code when
/// setting, or -1 for a rule number none of SL, Halcyon and OpenSim defines.
pub(crate) fn set_value_count(code: i32) -> i32 {
    match code {
        PRIM_MATERIAL
        | PRIM_PHYSICS
        | PRIM_TEMP_ON_REZ
        | PRIM_PHANTOM
        | PRIM_POSITION
        | PRIM_SIZE
        | PRIM_ROTATION
        | PRIM_CAST_SHADOWS
        | PRIM_NAME
        | PRIM_DESC
        | PRIM_ROT_LOCAL
        | PRIM_PHYSICS_SHAPE_TYPE
        | PRIM_POS_LOCAL
        | PRIM_LINK_TARGET
        | PRIM_SLICE
        | PRIM_ALLOW_UNSIT
        | PRIM_SCRIPTED_SIT_ONLY
        | PRIM_CLICK_ACTION
        | PRIM_SIT_FLAGS
        | PRIM_HEALTH => 1,
        PRIM_TYPE => 1,
        PRIM_FULLBRIGHT | PRIM_TEXGEN | PRIM_GLOW | PRIM_RENDER_MATERIAL | PRIM_DAMAGE
        | PRIM_COLLISION_SOUND => 2,
        PRIM_COLOR | PRIM_BUMP_SHINY | PRIM_TEXT | PRIM_OMEGA | PRIM_ALPHA_MODE
        | PRIM_SIT_TARGET => 3,
        PRIM_PROJECTOR | PRIM_REFLECTION_PROBE => 4,
        PRIM_TEXTURE | PRIM_POINT_LIGHT | PRIM_NORMAL | PRIM_GLTF_NORMAL => 5,
        PRIM_GLTF_EMISSIVE => 6,
        PRIM_FLEXIBLE | PRIM_GLTF_METALLIC_ROUGHNESS => 7,
        PRIM_SPECULAR => 8,
        PRIM_GLTF_BASE_COLOR => 10,
        IW_PRIM_ALPHA => 2,
        IW_PRIM_PROJECTOR => 5,
        IW_PRIM_PROJECTOR_ENABLED
        | IW_PRIM_PROJECTOR_TEXTURE
        | IW_PRIM_PROJECTOR_FOV
        | IW_PRIM_PROJECTOR_FOCUS
        | IW_PRIM_PROJECTOR_AMBIENCE => 1,
        PRIM_PHYSICS_MATERIAL => 5,
        _ => -1,
    }
}

/// `TypeValueCount` (22519-22523): the values `PRIM_TYPE` takes after its
/// shape code. An unknown shape code takes none, as Halcyon reads it.
pub(crate) fn type_value_count(prim_type: i32) -> i32 {
    match prim_type {
        PRIM_TYPE_BOX | PRIM_TYPE_CYLINDER | PRIM_TYPE_PRISM => 6,
        PRIM_TYPE_SPHERE => 5,
        PRIM_TYPE_TORUS | PRIM_TYPE_TUBE | PRIM_TYPE_RING => 11,
        PRIM_TYPE_SCULPT => 2,
        _ => 0,
    }
}

/// `GetValueCount` (22530-22538): the values a rule takes after its code when
/// getting — the face for the per-face rules, the link for `PRIM_LINK_TARGET`,
/// none for the rest. A rule number SL does not define takes none.
pub(crate) fn get_value_count(code: i32) -> i32 {
    match code {
        PRIM_TEXTURE
        | PRIM_COLOR
        | PRIM_BUMP_SHINY
        | PRIM_FULLBRIGHT
        | PRIM_TEXGEN
        | PRIM_GLOW
        | PRIM_SPECULAR
        | PRIM_NORMAL
        | PRIM_ALPHA_MODE
        | PRIM_RENDER_MATERIAL
        | PRIM_GLTF_NORMAL
        | PRIM_GLTF_EMISSIVE
        | PRIM_GLTF_METALLIC_ROUGHNESS
        | PRIM_GLTF_BASE_COLOR
        | IW_PRIM_ALPHA
        | PRIM_LINK_TARGET => 1,
        _ => 0,
    }
}

/// `SetRuleLength` (22540-22544): the whole length of the setter rule starting
/// at `idx` (its code included), or -1 for a rule number `set_value_count`
/// does not know. `PRIM_TYPE`'s length needs its shape code, so a `PRIM_TYPE`
/// with none left is 2 long.
pub(crate) fn set_rule_length(data: &[ListValue], idx: usize, code: i32) -> i32 {
    let mut count = set_value_count(code);
    if count < 0 {
        return -1;
    }
    if code == PRIM_TYPE
        && idx + 1 < data.len()
        && let Some(&ListValue::Int(prim_type)) = data.get(idx + 1)
    {
        count += type_value_count(prim_type);
    }
    1 + count
}

// ── The setter walk (SetPrimParams, LSLSystemAPI.cs 7801-7854) ──────────────

/// Where the setter walk stopped with a shout, and the rule number it counted
/// when it stopped (the pin's `rule` counter, 1-based over the rules it read,
/// not over the list positions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SetWalkStop {
    /// A rule code that is not an integer: the walk's
    /// "non-integer rule." shout, and the rules before it have applied.
    NonIntegerRule(usize),
    /// A rule number none of SL, Halcyon and OpenSim defines: the walk's
    /// "unknown rule." shout, and the rules before it have applied.
    UnknownRule(usize),
}

impl SetWalkStop {
    /// The shout body the pin's `ShoutError` carries (7801-7854's two
    /// `ShoutError` calls); the frame prefixes it and cuts the whole line as
    /// [`crate::notecard::script_error_shout`] does.
    pub(crate) fn body(&self) -> String {
        match self {
            Self::NonIntegerRule(rule) => {
                format!("llSetPrimitiveParams error running rule #{rule}: non-integer rule.")
            }
            Self::UnknownRule(rule) => {
                format!("llSetPrimitiveParams error running rule #{rule}: unknown rule.")
            }
        }
    }
}

/// The rule × prim applications one setter walk runs
/// (docs/LIMITS.md, `script.prim-params-set-applies`): the cap is the
/// Ferroan guard the pin has none of — the frame thread answers the scene
/// call (D39), so one call's scene work is bounded here, and a rule whose
/// applications would carry the walk past the cap does not run. The value is
/// 2^20, an order of magnitude above the largest product a sane script
/// reaches (docs/found/Q501.md records the review round that set it).
pub(crate) const SET_WALK_APPLY_CAP: u64 = 1_048_576;

/// The rule-body misses one setter walk collects into the answer it carries
/// (docs/LIMITS.md, `script.prim-params-set-shouts`). The pin speaks each miss
/// inside the rule that raised it and keeps none (`ShoutError`, 658-663; the
/// two rules that raise one, 7701 and 9895-9899), while Ferroan carries every
/// line the pin spoke on the one answer the call gives so the shim can speak
/// them inside the call in the order it spoke them — so the answer's block is
/// a size the caller's rule list and the selection drive together. A miss past
/// the cap is counted and not collected: the cap bounds the answer and not the
/// walk, and the rules after it still run as the pin runs them. The value is
/// the count at which the pin's own cut makes the block exactly 1,048,576
/// bytes — `ShoutError` cuts every line to `MaxChatBytes` (1024), and
/// [`crate::notecard::script_error_shout`] carries the cut line rather than
/// the rule's own text, so 1,024 lines are 1 MiB, the bound the other
/// script-supplied-text limits reuse. One miss cannot exceed one application,
/// so [`SET_WALK_APPLY_CAP`] still bounds the walk's work and this bounds the
/// memory one answer holds.
pub(crate) const PRIM_PARAMS_SET_SHOUT_CAP: u64 = 1_024;

/// Where the setter walk ended: at the end of the list, with one of the
/// pin's two shouts, on a rule the pin's own case threw out of the syscall, or
/// on the application cap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SetWalkEnd {
    /// The walk ran to the end of the list, or ended silently as the pin's
    /// own silent stops do; no shout rides it.
    Done,
    /// The walk stopped with one of the pin's two shouts; the rules before
    /// it have applied.
    Shouted(SetWalkStop),
    /// A rule the pin's case threw on and its own `switch` caught nothing: the
    /// exception left the syscall (`SyscallShim.cs` 1218-1228) and the
    /// scheduler stopped the script (`PhloxExecutionScheduler.cs` 1441-1449),
    /// so the walk ends here and the rules after it do not run. The text is
    /// the exception's own, which the engine carries in the kill's shout and
    /// in `RegionNote::Killed`. Only one of the pin's setter cases has no
    /// `try`/`catch` over its conversions — `case PRIM_TYPE` at 8395-8486 —
    /// so only that rule answers this; a short remainder is the pin's `break`
    /// and [`SetWalkEnd::Done`], not a throw.
    Threw(String),
    /// The walk stopped on the application cap — Ferroan's guard, not the
    /// pin's: the rule that would carry the walk past [`SET_WALK_APPLY_CAP`]
    /// does not run, the rules before it have applied, and `observed` is the
    /// count that would have been taken. The frame refuses the call on
    /// `script.prim-params-set-applies` with it.
    Capped { observed: u64 },
}

/// What one rule's applications share, rebuilt for every rule of the walk.
///
/// The three group-wide flag rules — `PRIM_PHYSICS`, `PRIM_PHANTOM` and
/// `PRIM_TEMP_ON_REZ` — each write the whole group from one prim
/// (`SetObjectPhysics`, `ScriptSetPhantomStatus` and `ScriptSetTemporaryStatus`,
/// `LSLSystemAPI.cs` 8017-8031), so a selection holding 128 members of one
/// group charges 128 applications here and does work for at most one of them:
/// the rest reach `UpdatePrimFlags`'s early return (`SceneObjectPart.cs`
/// 4937-4941) only after the frame's guard has rebuilt the group's id list and
/// visited every member to learn that, and a runtime visit clones the full part
/// and its inventory to do it. The pass lets a rule settle a group once and
/// skip the rest of that group's applications without entering the guard.
///
/// The charge and the cap are untouched. The walk still counts every
/// application it makes and still refuses on [`SET_WALK_APPLY_CAP`], because
/// the cap bounds the scene work one scene call may carry and the pin's own
/// walk visits every selected prim however little it does to them.
#[derive(Default)]
pub(crate) struct RulePass {
    settled: HashSet<u32>,
}

impl RulePass {
    /// Whether this rule has already settled `root`'s group — written it, or
    /// found it already standing at the bits the write would give every part.
    pub(crate) fn is_settled(&self, root: u32) -> bool {
        self.settled.contains(&root)
    }

    /// Settle `root`'s group for the rest of this rule.
    pub(crate) fn settle(&mut self, root: u32) {
        self.settled.insert(root);
    }
}

/// One prim's application of one rule, under a name because the type carries
/// the rule's arguments beside the exception text: the writing half of
/// [`PartReader`], which answers a rule's values for one part instead of
/// applying one to it. The last argument is the [`RulePass`] the walk rebuilds
/// for every rule, so a group-wide rule settles its group once and skips the
/// rest of that rule's applications.
pub(crate) type PartWriter<'a> =
    &'a mut (dyn FnMut(u32, i32, &[ListValue], &mut RulePass) -> Option<String> + 'a);

/// The setter walk: each rule in turn, on every prim the caller's list holds.
///
/// Every rule is read by SL's value count ([`set_rule_length`]), so a rule the
/// frame does not act on is skipped whole and the rules after it still apply.
/// `PRIM_LINK_TARGET` re-points the rules after it at the prims its link
/// selects, through `resolve_link` — the pin's `GetLinkParts` (7050-7079),
/// which the stored scene already carries as `link_parts`. A rule that is not
/// an integer, or a rule number none of the three defines, ends the walk with
/// the pin's shout — the answer carries it; the rules before it have applied.
/// A rule whose values run past the end of the list ends the walk silently.
/// The pin's seated-avatar branch (the `sitters` parameter at 7801 and the
/// `SetSitterPrimRule` calls at 7841-7849) walks an empty list here: Ferroan
/// resolves no sitter, and docs/found/Q501.md records the gap. The pin's
/// `LogUnimplementedPrimRule` (7859-7865) is a server-log line with no
/// counterpart, so `apply` answers nothing.
///
/// `parts` is the caller's resolved selection and the walk re-points it at
/// every `PRIM_LINK_TARGET`; `apply` runs per rule per prim, in the pin's
/// order, over the list's remainder from the rule's first value. Its
/// [`PartWriter`] also takes the [`RulePass`] that rule's applications share,
/// rebuilt per rule, so a rule that writes a whole group from one prim can skip
/// the group's other prims without the walk knowing which rules do.
///
/// `apply` answers `None` for a rule that ran or that the pin's own `break`
/// skipped, and `Some(text)` for a rule the pin's case threw on: the text is
/// the .NET exception's own message, the walk stops at that prim, and the
/// [`SetWalkEnd::Threw`] answer carries it for the frame to refuse the call
/// with. The rules before it stay applied, as a shout's do; the rules after it
/// never run, because on the pin the exception unwound out of `SetPrimParams`
/// rather than out of one rule.
///
/// The walk counts its applications and stops on [`SET_WALK_APPLY_CAP`] —
/// Ferroan's guard the pin has none of (docs/found/Q501.md): a rule whose
/// applications would carry the walk past the cap does not run, and the
/// [`SetWalkEnd::Capped`] answer carries the count that would have been
/// taken for the frame's refusal.
pub(crate) fn set_walk(
    rules: &[ListValue],
    parts: &mut Vec<u32>,
    resolve_link: &dyn Fn(i32) -> Vec<u32>,
    apply: PartWriter<'_>,
) -> SetWalkEnd {
    let mut idx = 0usize;
    let mut rule = 0usize;
    let mut applies: u64 = 0;

    while idx < rules.len() {
        rule += 1;
        let Some(&ListValue::Int(code)) = rules.get(idx) else {
            return SetWalkEnd::Shouted(SetWalkStop::NonIntegerRule(rule));
        };
        let length = set_rule_length(rules, idx, code);
        if length < 0 {
            return SetWalkEnd::Shouted(SetWalkStop::UnknownRule(rule));
        }
        let length = length as usize;
        if idx + length > rules.len() {
            // The values run past the end of the list: the walk ends, and no
            // shout rides it (7824).
            return SetWalkEnd::Done;
        }
        let values = idx + 1;
        idx += length;

        if code == PRIM_LINK_TARGET {
            let Some(&ListValue::Int(link)) = rules.get(values) else {
                // A link that is not an integer ends the walk silently
                // (7830).
                return SetWalkEnd::Done;
            };
            *parts = resolve_link(link);
            continue;
        }

        let need = parts.len() as u64;
        if applies.saturating_add(need) > SET_WALK_APPLY_CAP {
            // The rule's applications would carry the walk past the cap: the
            // rule does not run, and the count it would have taken is the
            // refusal's observed value.
            return SetWalkEnd::Capped {
                observed: applies.saturating_add(need),
            };
        }
        // One pass per rule, not per call: a rule that writes the whole group
        // from one prim settles it here and skips the rest of this rule's
        // applications, and the next rule starts with an empty set so a list
        // that repeats a rule writes it again.
        let mut pass = RulePass::default();
        for &part in parts.iter() {
            applies += 1;
            if let Some(message) = apply(part, code, &rules[values..], &mut pass) {
                // The rule threw: the exception left the syscall and stopped
                // the script, so the walk ends at this prim. The applications
                // already charged stay charged, and the rules after this one
                // never run — on the pin the exception unwound out of
                // `SetPrimParams`, not out of a single rule.
                return SetWalkEnd::Threw(message);
            }
        }
        // The pin's `LogUnimplementedPrimRule` for a list the prims are on and
        // no prim acted on: a server-log line (7859-7865), no counterpart.
    }

    SetWalkEnd::Done
}

// ── The getter walk (GetPrimParams, LSLSystemAPI.cs 8573-8615) ──────────────

/// The getter walk: the rules up to the first `PRIM_LINK_TARGET` read from the
/// prims given, each rule for every prim before the next rule
/// (`[r1(p1), r1(p2), r2(p1), r2(p2)]`, the pin's own order at 8601-8602); the
/// rules after a `PRIM_LINK_TARGET` read from the prims its link selects,
/// through `resolve_link`.
///
/// The walk finds each `PRIM_LINK_TARGET` by the getter value counts
/// ([`get_value_count`]), so a per-face rule's face is never mistaken for a
/// rule. A rule number the table does not know advances one element and
/// contributes nothing; a rule whose values run past the end of its segment is
/// cut to the segment (8598). The walk never shouts — a rule the
/// per-part reader does not answer contributes nothing to the list. The
/// seated-avatar branch (`GetSitterPrimParams`, 8643 onward) walks an empty
/// list here, as on the setter.
///
/// `read` is the frame's per-part reader over one rule's slice: it appends the
/// answers the slice's rules give for the part, in the pin's per-part walk's
/// shape (its rule-code conversion at 9044 is [`get_code`], and its unknown-code
/// default consumes the rule's getter value counts, 9400-9402).
///
/// The walk counts its rule × prim reads and stops on [`GET_WALK_READ_CAP`] —
/// Ferroan's guard the pin has none of (Q501's review round): the byte charge
/// bounds the answers built and a rule the reader does not answer builds
/// none, so the reads are the workload the cap reaches; a rule whose reads
/// would carry the walk past the cap does not run, and the
/// [`GetWalkEnd::Capped`] answer carries the count that would have been taken
/// for the frame's refusal.
pub(crate) type PartReader<'a> = &'a mut (dyn FnMut(u32, &[ListValue], &mut Vec<ListValue>) + 'a);

/// The rule × prim reads one getter walk performs (docs/LIMITS.md,
/// `script.prim-params-get-reads`): the answer's byte charge bounds the
/// answers built, and a rule the reader does not answer builds none — so the
/// walk counts its reads the way [`set_walk`] counts its applications, and
/// the cap is the setter's, the same order of frame-thread work per read as
/// per application (Q501's review round; docs/found/Q501.md records it).
pub(crate) const GET_WALK_READ_CAP: u64 = 1_048_576;

/// Where the getter walk ended: at the end of its rules with the answer, on
/// the answer's byte charge, or on the read cap.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum GetWalkEnd {
    /// The walk ran its rules to their ends; the list is the answer.
    Done(Vec<ListValue>),
    /// The walk stopped on the answer's charge: an appended batch carried the
    /// list past `script.scene-list-bytes`, the charge reported the refusal
    /// on that id, and the frame refuses the call with the encoder's own
    /// text. An answer past the budget is refused before the frame builds it
    /// (Q501's review round), where the bridge's encoder would have refused
    /// it after building the whole list.
    Refused,
    /// The walk stopped on the read cap — Ferroan's guard, not the pin's: the
    /// rule that would carry the walk past [`GET_WALK_READ_CAP`] does not run,
    /// and `observed` is the count that would have been taken. The frame
    /// refuses the call on `script.prim-params-get-reads` with it.
    Capped { observed: u64 },
}

pub(crate) fn get_walk(
    rules: &[ListValue],
    parts: &[u32],
    resolve_link: &dyn Fn(i32) -> Vec<u32>,
    read: PartReader<'_>,
) -> GetWalkEnd {
    let mut result: Vec<ListValue> = Vec::new();
    let mut entries: u64 = 0;
    let mut text: u64 = 0;
    let mut reads: u64 = 0;
    let mut current: Vec<u32> = parts.to_vec();
    let mut start = 0usize;

    loop {
        // The scan for the next PRIM_LINK_TARGET (8580-8587): a rule the
        // table does not know advances one element; a non-integer element
        // ends the scan.
        let mut idx = start;
        let mut target: Option<usize> = None;
        while idx < rules.len() {
            let Some(&ListValue::Int(code)) = rules.get(idx) else {
                break;
            };
            if code == PRIM_LINK_TARGET {
                target = Some(idx);
                break;
            }
            idx += 1 + get_value_count(code) as usize;
        }

        let end = target.unwrap_or(rules.len());
        let mut r = start;
        while r < end {
            let len = match rules.get(r) {
                Some(ListValue::Int(rc)) => 1 + get_value_count(*rc) as usize,
                _ => end - r,
            };
            let len = if r + len > end { end - r } else { len };
            let one = &rules[r..r + len];
            let need = current.len() as u64;
            if reads.saturating_add(need) > GET_WALK_READ_CAP {
                // The rule's reads would carry the walk past the cap: the
                // rule does not run, and the count it would have taken is the
                // refusal's observed value (Q501's review round).
                return GetWalkEnd::Capped {
                    observed: reads.saturating_add(need),
                };
            }
            for &part in current.iter() {
                reads += 1;
                let before = result.len();
                read(part, one, &mut result);
                // The answer's charge, run with the encoder's own accounting
                // before the frame builds any more of it (Q501's review
                // round): a batch past `script.scene-list-bytes` stops the
                // walk, and the charge has reported the refusal on that id.
                if !charge_answer_items(&result[before..], &mut entries, &mut text, 0) {
                    return GetWalkEnd::Refused;
                }
            }
            r += len;
        }

        // The re-point (8609-8612): a target with no integer link after it, or
        // none at all, ends the walk.
        let Some(target) = target else {
            break;
        };
        if target + 1 >= rules.len() {
            break;
        }
        let Some(&ListValue::Int(link)) = rules.get(target + 1) else {
            break;
        };
        current = resolve_link(link);
        start = target + 2;
    }

    GetWalkEnd::Done(result)
}

// ── The element conversions the rule bodies run ─────────────────────────────

/// The pin's `data[idx++].ToString()` over a list element — `PRIM_TEXT`'s text
/// (8053), `PRIM_NAME`'s name (8491) and `PRIM_DESC`'s description (8499).
///
/// The integer and the float carry their .NET `ToString` text — the float's
/// is [`float_text`], the pin's `float.ToString()`, measured against the pin's
/// assemblies on this host; the text and the key carry their bytes decoded;
/// the vector and the rotation carry the OpenMetaverse types' own rendering,
/// `"<x, y, z>"` and `"<x, y, z, w>"` comma-space with each component the
/// .NET float text (probed: `Vector3(1.5, -2, 0.25)` answers `<1.5, -2, 0.25>`
/// and `Quaternion(0, 0, 0.70710678, 0.70710678)` answers
/// `<0, 0, 0.70710677, 0.70710677>`). The key renders as the dashed UUID its
/// box carries; a key whose bytes are not sixteen answers its lossy bytes, a
/// shape the engine's marshalling does not produce.
///
/// `None` is the engine-unreachable shapes: a list element and a null. The
/// engine marshals no nested list into a rule's values (its compiler refuses
/// them) and LSL has no null; the pin's answer for either is an unhandled
/// exception (`.ToString()` on a null) or a boxed array's type name, and the
/// frame skips the rule for both.
pub(crate) fn element_to_string(value: &ListValue) -> Option<String> {
    match value {
        ListValue::Text(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
        ListValue::Key(bytes) => Some(key_to_string(bytes)),
        ListValue::Int(i) => Some(i.to_string()),
        ListValue::Float(f) => Some(float_text(*f)),
        ListValue::Vector([x, y, z]) => Some(format!(
            "<{}, {}, {}>",
            float_text(*x),
            float_text(*y),
            float_text(*z)
        )),
        ListValue::Rotation([x, y, z, w]) => Some(format!(
            "<{}, {}, {}, {}>",
            float_text(*x),
            float_text(*y),
            float_text(*z),
            float_text(*w)
        )),
        ListValue::List(_) | ListValue::Null => None,
    }
}

/// The pin's `data[idx] is not string` over one rule value, for the rules that
/// test the type instead of stringifying it: `PRIM_COLLISION_SOUND` (8291) and
/// the `PRIM_GLTF_*` family's `GltfTexture` (20057) at Pin10 7dbaf74dd6.
///
/// The two text-shaped tags are the one string, and the pin says so outright:
/// `llGetListEntryType`'s comment at `LSLSystemAPI.cs` 16127-16129 reads "Keys
/// are strings in Phlox's lists: a string that parses as a UUID reports
/// TYPE_KEY", and its own test at 16129 `UUID.TryParse`es the string rather
/// than finding a key box. `GltfTexture` (20052-20062) agrees from the other
/// side, trying the name as an inventory item name and only then parsing it,
/// which no key literal could reach had the engine refused it as a non-string.
/// So Ferroan's `Key` tag is the pin's `string` too, rendered here through
/// [`key_to_string`], and its `Text` tag crosses as the engine's own text. An
/// integer, a float, a vector, a rotation, a nested list and a null all refuse,
/// and [`element_to_string`] is the lenient reading the rules that call
/// `.ToString()` first take.
pub(crate) fn rule_text(value: &ListValue) -> Option<String> {
    match value {
        ListValue::Text(bytes) => Some(crate::dialog::strict_text(bytes)),
        ListValue::Key(bytes) => Some(key_to_string(bytes)),
        _ => None,
    }
}

/// A key element's `ToString()`: the dashed lower-case UUID the pin's box
/// carries, or the lossy bytes for a shape the engine's marshalling does not
/// produce.
fn key_to_string(bytes: &[u8]) -> String {
    match Uuid::from_slice(bytes) {
        Ok(uuid) => uuid.to_string(),
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// The pin's `(float)Convert.ToDouble(data[idx + 2])` for `PRIM_TEXT`'s alpha
/// (8051-8052), and the same call for PRIM_COLOR's alpha (7881), PRIM_TEXTURE's
/// rotation (7896), PRIM_GLOW's glow (7920), PRIM_OMEGA's spin rate and gain
/// (8064-8065) and the type, flexible and point-light rules' floats, which
/// [`crate::prim_shape::prim_double`] and
/// [`crate::prim_params_faces::read_converted_float`] both reach through here.
///
/// The integer and the float widen exactly; the text carries
/// [`convert_to_double`], the pin's own method over the element's string, which
/// refuses what it cannot parse and the frame then skips the rule for, as the
/// pin's `catch` does; the null converts to zero, which `Convert.ToDouble((object)
/// null)` answers; and a vector, a rotation or a list throws `InvalidCastException`
/// the pin's catch turns into a skipped rule, so they answer `None`.
///
/// The key arm is not the row's: the element is a key and not a string, and the
/// arm renders it and parses the rendering, which no UUID does — the dashes and
/// the hex letters refuse both grammars — so it answers `None` whatever it reads
/// and stays on [`try_parse_double`].
pub(crate) fn alpha_to_f64(value: &ListValue) -> Option<f64> {
    match value {
        ListValue::Int(i) => Some(f64::from(*i)),
        ListValue::Float(f) => Some(f64::from(*f)),
        ListValue::Text(bytes) => Some(convert_to_double(&String::from_utf8_lossy(bytes))?),
        ListValue::Key(bytes) => try_parse_double(&key_to_string(bytes)),
        ListValue::Null => Some(0.0),
        ListValue::Vector(_) | ListValue::Rotation(_) | ListValue::List(_) => None,
    }
}

/// The pin's `PrimFloat` (7324-7333 at Pin10 7dbaf74dd6), the float a rule
/// value must be for `PRIM_DAMAGE`, `PRIM_COLLISION_SOUND` and
/// `PRIM_PHYSICS_MATERIAL` to read it.
///
/// This conversion is **strict**, and the difference from
/// [`alpha_to_f64`]'s `Convert.ToDouble` is the whole of its behaviour: the
/// switch names `float`, `double` and `int` and answers `false` for
/// everything else, so a string that parses, a null and a key all refuse where
/// `Convert.ToDouble` would have taken them, and the rule the value belongs to
/// is skipped rather than stopped — the walk's `break` at 8024 and its
/// neighbours run after the failed pattern, and the rules before it stand.
///
/// The integer narrows with C#'s `f = i`, a `float` carries and a `double`
/// rounds to the nearest `float`; [`ListValue::Float`] already holds one of
/// those two, so the three arms are one.
pub(crate) fn prim_float(value: &ListValue) -> Option<f32> {
    match value {
        ListValue::Int(i) => Some(f64::from(*i) as f32),
        ListValue::Float(f) => Some(*f),
        ListValue::Text(_) | ListValue::Key(_) | ListValue::Null => None,
        ListValue::Vector(_) | ListValue::Rotation(_) | ListValue::List(_) => None,
    }
}

/// `Convert.ToInt32` over a rule code — the per-part getter reader's lenient
/// conversion (9044), which the outer walk's exact `is int` pattern (8583) is
/// not.
///
/// The integer carries; the float and the parsed text round to the nearest
/// integer with ties to even, as `Convert.ToInt32` rounds, and a value outside
/// the 32-bit range or not finite throws the `OverflowException` the pin's
/// `catch` turns into a stopped reader, so they answer `None`; a text or key
/// the parse refuses answers `None` for the same reason; the null converts to
/// zero, which `Convert.ToInt32((object)null)` answers; and a vector, a
/// rotation or a list throws `InvalidCastException`, so they answer `None`.
pub(crate) fn get_code(value: &ListValue) -> Option<i32> {
    fn to_int32(d: f64) -> Option<i32> {
        if !d.is_finite() {
            return None;
        }
        let rounded = d.round_ties_even();
        if rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
            return None;
        }
        Some(rounded as i32)
    }
    match value {
        ListValue::Int(i) => Some(*i),
        ListValue::Float(f) => to_int32(f64::from(*f)),
        ListValue::Text(bytes) => {
            try_parse_double(&String::from_utf8_lossy(bytes)).and_then(to_int32)
        }
        ListValue::Key(bytes) => try_parse_double(&key_to_string(bytes)).and_then(to_int32),
        ListValue::Null => Some(0),
        ListValue::Vector(_) | ListValue::Rotation(_) | ListValue::List(_) => None,
    }
}

/// `CapPrimName` (1821-1825): the name at 63 UTF-16 code units, the cut the
/// `PRIM_NAME` rule stores through the `Name` setter. The setter's own
/// `osUTF8(value, 63)` field is not what the `Name` getter reads back — the
/// getter answers `osUTF8LargeName`, the setter's uncapped field
/// (`SceneObjectPart.cs` 691-698) — so the unit cut is the whole of it, and
/// the recording's multibyte name case is the record of that.
///
/// The pin's `Substring(0, 63)` can split an astral character in two: the high
/// surrogate alone, which the UTF-8 encoder answers with one replacement
/// character. This cut answers the same character for the same input; a
/// BMP character is one unit and never splits.
pub(crate) fn cap_prim_name(name: &str) -> String {
    let mut units = 0usize;
    for (i, c) in name.char_indices() {
        let width = c.len_utf16();
        if units + width > 63 {
            if width == 2 && units < 63 {
                let mut out = name[..i].to_owned();
                out.push('\u{FFFD}');
                return out;
            }
            return name[..i].to_owned();
        }
        units += width;
    }
    name.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(i: i32) -> ListValue {
        ListValue::Int(i)
    }
    fn text(s: &str) -> ListValue {
        ListValue::Text(s.as_bytes().to_vec())
    }

    // ── The count tables ────────────────────────────────────────────────────

    #[test]
    fn the_setter_table_answers_the_rules_the_pin_names() {
        assert_eq!(set_value_count(PRIM_POSITION), 1);
        assert_eq!(set_value_count(PRIM_SIZE), 1);
        assert_eq!(set_value_count(PRIM_ROTATION), 1);
        assert_eq!(set_value_count(PRIM_ROT_LOCAL), 1);
        assert_eq!(set_value_count(PRIM_POS_LOCAL), 1);
        assert_eq!(set_value_count(PRIM_NAME), 1);
        assert_eq!(set_value_count(PRIM_DESC), 1);
        assert_eq!(set_value_count(PRIM_LINK_TARGET), 1);
        assert_eq!(set_value_count(PRIM_TEXT), 3);
        assert_eq!(set_value_count(PRIM_COLOR), 3);
        assert_eq!(set_value_count(PRIM_TEXTURE), 5);
        assert_eq!(set_value_count(PRIM_PHYSICS_MATERIAL), 5);
        assert_eq!(set_value_count(IW_PRIM_ALPHA), 2);
        assert_eq!(set_value_count(IW_PRIM_PROJECTOR), 5);
        assert_eq!(set_value_count(9999), -1);
        assert_eq!(set_value_count(-1), -1);
    }

    #[test]
    fn the_rule_length_carries_the_shape_code_and_stops_at_unknown() {
        // PRIM_TYPE box: code + shape + 6 values.
        let box_rule = [int(PRIM_TYPE), int(PRIM_TYPE_BOX)];
        assert_eq!(set_rule_length(&box_rule, 0, PRIM_TYPE), 8);
        // A PRIM_TYPE with no shape code left is 2 long.
        assert_eq!(set_rule_length(&[], 0, PRIM_TYPE), 2);
        // An unknown shape code takes none.
        let unknown_shape = [int(PRIM_TYPE), int(99)];
        assert_eq!(set_rule_length(&unknown_shape, 0, PRIM_TYPE), 2);
        // The shape code must be an integer: a float one is not a shape code.
        let float_shape = [int(PRIM_TYPE), ListValue::Float(0.0)];
        assert_eq!(set_rule_length(&float_shape, 0, PRIM_TYPE), 2);
        // The size rule is 2 long, the text rule 4.
        assert_eq!(set_rule_length(&[], 0, PRIM_SIZE), 2);
        assert_eq!(set_rule_length(&[], 0, PRIM_TEXT), 4);
        // An unknown rule is -1 whatever follows it.
        assert_eq!(set_rule_length(&[int(9999)], 0, 9999), -1);
    }

    #[test]
    fn the_getter_table_answers_the_face_rules_and_the_link() {
        assert_eq!(get_value_count(PRIM_LINK_TARGET), 1);
        assert_eq!(get_value_count(PRIM_COLOR), 1);
        assert_eq!(get_value_count(PRIM_TEXTURE), 1);
        assert_eq!(get_value_count(IW_PRIM_ALPHA), 1);
        // Every rule Q501 reads takes none.
        assert_eq!(get_value_count(PRIM_POSITION), 0);
        assert_eq!(get_value_count(PRIM_SIZE), 0);
        assert_eq!(get_value_count(PRIM_ROTATION), 0);
        assert_eq!(get_value_count(PRIM_ROT_LOCAL), 0);
        assert_eq!(get_value_count(PRIM_POS_LOCAL), 0);
        assert_eq!(get_value_count(PRIM_NAME), 0);
        assert_eq!(get_value_count(PRIM_DESC), 0);
        assert_eq!(get_value_count(PRIM_TEXT), 0);
        assert_eq!(get_value_count(9999), 0);
    }

    // ── The setter walk ─────────────────────────────────────────────────────

    /// Records every `(part, code)` the walk applied, in order. No rule throws.
    fn recorder(
        log: &mut Vec<(u32, i32)>,
    ) -> impl FnMut(u32, i32, &[ListValue], &mut RulePass) -> Option<String> {
        move |part: u32, code: i32, _values: &[ListValue], _pass: &mut RulePass| {
            log.push((part, code));
            None
        }
    }

    #[test]
    fn the_setter_walk_applies_each_rule_to_each_prim_in_order() {
        let rules = [
            int(PRIM_SIZE),
            ListValue::Vector([1.0, 1.0, 1.0]),
            int(PRIM_NAME),
            text("A"),
        ];
        let mut parts = vec![7u32, 8];
        let mut log = Vec::new();
        let stop = set_walk(&rules, &mut parts, &|_| Vec::new(), &mut recorder(&mut log));
        assert_eq!(stop, SetWalkEnd::Done);
        // Each rule for every prim, the setter's order (7837-7838).
        assert_eq!(
            log,
            vec![
                (7, PRIM_SIZE),
                (8, PRIM_SIZE),
                (7, PRIM_NAME),
                (8, PRIM_NAME)
            ]
        );
    }

    /// The pass one rule's applications share is rebuilt for every rule, so a
    /// group-wide rule settles a group once inside the rule and settles it
    /// again in the next.
    ///
    /// Both halves matter. Within a rule the second prim of a group sees the
    /// group settled and skips the guard's scan of every member; across rules
    /// the set is empty again, so a list that repeats a group-wide rule writes
    /// it again rather than answering the repeat with the first write's verdict.
    /// The charge is untouched either way — the walk still counts every
    /// application it makes, settled or not — which is what keeps
    /// `docs/limits/script.prim-params-set-applies.md` counting applications.
    #[test]
    fn the_rule_pass_is_shared_within_a_rule_and_rebuilt_for_the_next() {
        let rules = [int(PRIM_PHYSICS), int(1), int(PRIM_PHYSICS), int(1)];
        let mut parts = vec![7u32, 8];
        let mut seen = Vec::new();
        let stop = set_walk(
            &rules,
            &mut parts,
            &|_| Vec::new(),
            &mut |part, _, _, pass| {
                seen.push((part, pass.is_settled(7)));
                pass.settle(7);
                None
            },
        );
        assert_eq!(stop, SetWalkEnd::Done);
        assert_eq!(seen, vec![(7, false), (8, true), (7, false), (8, true)]);
    }

    #[test]
    fn a_non_integer_rule_code_stops_the_walk_with_its_rule_number() {
        let rules = [
            int(PRIM_SIZE),
            ListValue::Vector([1.0, 1.0, 1.0]),
            ListValue::Vector([1.0, 0.0, 0.0]),
            int(PRIM_NAME),
            text("NeverName"),
        ];
        let mut parts = vec![7u32];
        let mut log = Vec::new();
        let stop = set_walk(&rules, &mut parts, &|_| Vec::new(), &mut recorder(&mut log));
        // The rule counter counts rules, and the vector is rule #2.
        assert_eq!(stop, SetWalkEnd::Shouted(SetWalkStop::NonIntegerRule(2)));
        match stop {
            SetWalkEnd::Shouted(stop) => assert_eq!(
                stop.body(),
                "llSetPrimitiveParams error running rule #2: non-integer rule."
            ),
            other => panic!("the walk ended {other:?}"),
        }
        // The rules before it have applied.
        assert_eq!(log, vec![(7, PRIM_SIZE)]);
    }

    #[test]
    fn an_unknown_rule_number_stops_the_walk_with_its_rule_number() {
        let rules = [
            int(PRIM_SIZE),
            ListValue::Vector([1.0, 1.0, 1.0]),
            int(8888),
            int(PRIM_NAME),
            text("NeverName3"),
        ];
        let mut parts = vec![7u32];
        let mut log = Vec::new();
        let stop = set_walk(&rules, &mut parts, &|_| Vec::new(), &mut recorder(&mut log));
        // Rule #2 is the unknown one, not the list position: the size rule ran
        // as rule #1 and applied.
        assert_eq!(stop, SetWalkEnd::Shouted(SetWalkStop::UnknownRule(2)));
        match stop {
            SetWalkEnd::Shouted(stop) => assert_eq!(
                stop.body(),
                "llSetPrimitiveParams error running rule #2: unknown rule."
            ),
            other => panic!("the walk ended {other:?}"),
        }
        assert_eq!(log, vec![(7, PRIM_SIZE)]);
    }

    #[test]
    fn a_rule_past_the_end_of_the_list_ends_the_walk_silently() {
        // The name rule applies; the size rule's value is missing.
        let rules = [int(PRIM_NAME), text("StopName"), int(PRIM_SIZE)];
        let mut parts = vec![7u32];
        let mut log = Vec::new();
        let stop = set_walk(&rules, &mut parts, &|_| Vec::new(), &mut recorder(&mut log));
        assert_eq!(stop, SetWalkEnd::Done);
        assert_eq!(log, vec![(7, PRIM_NAME)]);
    }

    #[test]
    fn a_link_target_re_points_the_rules_after_it() {
        let rules = [
            int(PRIM_SIZE),
            ListValue::Vector([1.0, 1.0, 1.0]),
            int(PRIM_LINK_TARGET),
            int(2),
            int(PRIM_NAME),
            text("ChildName"),
        ];
        let mut parts = vec![7u32];
        let mut log = Vec::new();
        let stop = set_walk(
            &rules,
            &mut parts,
            &|link| vec![90 + link as u32],
            &mut recorder(&mut log),
        );
        assert_eq!(stop, SetWalkEnd::Done);
        // The size rule ran on the caller's prim; the target re-pointed the
        // rules after it at link 2's prim.
        assert_eq!(log, vec![(7, PRIM_SIZE), (92, PRIM_NAME)]);
        assert_eq!(parts, vec![92]);
    }

    #[test]
    fn a_link_target_whose_link_is_not_an_integer_ends_the_walk_silently() {
        let rules = [
            int(PRIM_NAME),
            text("Before"),
            int(PRIM_LINK_TARGET),
            ListValue::Vector([1.0, 0.0, 0.0]),
            int(PRIM_NAME),
            text("NeverName4"),
        ];
        let mut parts = vec![7u32];
        let mut log = Vec::new();
        let stop = set_walk(&rules, &mut parts, &|_| vec![99], &mut recorder(&mut log));
        assert_eq!(stop, SetWalkEnd::Done);
        assert_eq!(log, vec![(7, PRIM_NAME)]);
        // The walk ended before the re-point: the selection is the caller's.
        assert_eq!(parts, vec![7]);
    }

    #[test]
    fn an_unimplemented_rule_is_skipped_whole_and_the_rules_after_it_apply() {
        // PRIM_PROJECTOR: four values the frame does not act on, so the walk
        // steps over all four by the rule's own count and the name rule after it
        // still runs. PRIM_OMEGA was this test's example until Q504's second
        // pass gave the rule an arm of its own, and a rule with an arm is no
        // longer the skip the test is about.
        let rules = [
            int(PRIM_PROJECTOR),
            ListValue::Vector([0.0, 1.0, 0.0]),
            ListValue::Float(1.0),
            ListValue::Int(0),
            ListValue::Float(0.5),
            int(PRIM_NAME),
            text("After"),
        ];
        let mut parts = vec![7u32];
        let mut log = Vec::new();
        let stop = set_walk(&rules, &mut parts, &|_| Vec::new(), &mut recorder(&mut log));
        assert_eq!(stop, SetWalkEnd::Done);
        assert_eq!(log, vec![(7, PRIM_PROJECTOR), (7, PRIM_NAME)]);
    }

    #[test]
    fn a_rule_that_throws_ends_the_walk_and_carries_the_exception_text() {
        // The pin's `case PRIM_TYPE` (8395-8486) has no `try`/`catch` over its
        // conversions, so an exception leaves the syscall and stops the script:
        // the walk ends at the throwing prim, the rule before it stays applied,
        // and the rule after it never runs (Q502's review round,
        // docs/found/Q502.md). The text is the exception's own, measured on the
        // runtime the oracle builds against.
        let rules = [
            int(PRIM_NAME),
            text("Before"),
            int(PRIM_TYPE),
            text("abc"),
            int(PRIM_NAME),
            text("Never"),
        ];
        let mut parts = vec![7u32, 8];
        let mut log = Vec::new();
        let thrown = "The input string 'abc' was not in a correct format.".to_owned();
        let mut once = Some(thrown.clone());
        let stop = set_walk(
            &rules,
            &mut parts,
            &|_| Vec::new(),
            &mut |part, code, _, _| {
                log.push((part, code));
                if code == PRIM_TYPE {
                    // Thrown on the first prim, so the walk must not reach 8.
                    return once.take();
                }
                None
            },
        );
        assert_eq!(stop, SetWalkEnd::Threw(thrown));
        assert_eq!(
            log,
            vec![(7, PRIM_NAME), (8, PRIM_NAME), (7, PRIM_TYPE)],
            "the walk ran on past the rule that threw, or reached the second prim \
             after it"
        );
    }

    // ── The getter walk ─────────────────────────────────────────────────────

    /// A reader that records `(part, the slice's first code)` per answer, so
    /// the order and the segmentation are the record.
    fn reader(log: &mut Vec<(u32, i32)>) -> impl FnMut(u32, &[ListValue], &mut Vec<ListValue>) {
        move |part: u32, slice: &[ListValue], out: &mut Vec<ListValue>| {
            let first = match slice.first() {
                Some(ListValue::Int(code)) => *code,
                _ => -2,
            };
            log.push((part, first));
            out.push(int(first));
        }
    }

    #[test]
    fn each_rule_reads_every_prim_before_the_next_rule() {
        let rules = [int(PRIM_SIZE), int(PRIM_NAME)];
        let mut log = Vec::new();
        let GetWalkEnd::Done(out) =
            get_walk(&rules, &[7, 8], &|_| Vec::new(), &mut reader(&mut log))
        else {
            panic!("the walk refused");
        };
        assert_eq!(
            log,
            vec![
                (7, PRIM_SIZE),
                (8, PRIM_SIZE),
                (7, PRIM_NAME),
                (8, PRIM_NAME)
            ]
        );
        assert_eq!(
            out,
            vec![
                int(PRIM_SIZE),
                int(PRIM_SIZE),
                int(PRIM_NAME),
                int(PRIM_NAME)
            ]
        );
    }

    #[test]
    fn a_link_target_mid_list_re_points_the_rules_after_it() {
        // [7, 34, 2, 6]: the size rule reads from the caller's prim, then the
        // target re-points the position rule at link 2's prim.
        let rules = [
            int(PRIM_SIZE),
            int(PRIM_LINK_TARGET),
            int(2),
            int(PRIM_POSITION),
        ];
        let mut log = Vec::new();
        let GetWalkEnd::Done(out) = get_walk(
            &rules,
            &[7],
            &|link| vec![200 + link as u32],
            &mut reader(&mut log),
        ) else {
            panic!("the walk refused");
        };
        assert_eq!(log, vec![(7, PRIM_SIZE), (202, PRIM_POSITION)]);
        assert_eq!(out, vec![int(PRIM_SIZE), int(PRIM_POSITION)]);
    }

    #[test]
    fn a_face_rule_does_not_give_its_face_to_the_target_scan() {
        // [18, 0, 34, 2, 6]: the colour rule's face 0 is consumed by the
        // getter value count, so the 34 is found as the target and not the 0.
        let rules = [
            int(PRIM_COLOR),
            int(0),
            int(PRIM_LINK_TARGET),
            int(2),
            int(PRIM_POSITION),
        ];
        let mut log = Vec::new();
        let GetWalkEnd::Done(_) = get_walk(&rules, &[7], &|_| vec![202], &mut reader(&mut log))
        else {
            panic!("the walk refused");
        };
        assert_eq!(log, vec![(7, PRIM_COLOR), (202, PRIM_POSITION)]);
    }

    #[test]
    fn a_non_integer_first_element_hands_the_whole_tail_to_the_reader() {
        // The outer scan stops at the vector and the segment runs to the end:
        // the reader gets both elements and its own conversion decides (the
        // frame's reader stops at the vector, answering nothing).
        let rules = [ListValue::Vector([1.0, 0.0, 0.0]), int(PRIM_SIZE)];
        let mut log = Vec::new();
        let GetWalkEnd::Done(_) = get_walk(&rules, &[7], &|_| Vec::new(), &mut reader(&mut log))
        else {
            panic!("the walk refused");
        };
        assert_eq!(log, vec![(7, -2)]);
    }

    #[test]
    fn a_trailing_link_target_with_no_link_after_it_ends_the_walk() {
        let rules = [int(PRIM_SIZE), int(PRIM_LINK_TARGET)];
        let mut log = Vec::new();
        let GetWalkEnd::Done(out) = get_walk(&rules, &[7], &|_| vec![99], &mut reader(&mut log))
        else {
            panic!("the walk refused");
        };
        // The size rule reads; the bare target re-points nothing.
        assert_eq!(log, vec![(7, PRIM_SIZE)]);
        assert_eq!(out, vec![int(PRIM_SIZE)]);
    }

    // ── The walks' bounds (Q501's review round) ─────────────────────────────

    #[test]
    fn the_setter_walk_runs_to_exactly_the_application_cap() {
        // Two rules over cap/2 prims: the applications land on the cap and
        // the walk runs to its end.
        let rules = [
            int(PRIM_NAME),
            text("AtCap"),
            int(PRIM_SIZE),
            ListValue::Vector([1.0, 1.0, 1.0]),
        ];
        let mut parts = vec![0u32; (SET_WALK_APPLY_CAP / 2) as usize];
        let mut applied: u64 = 0;
        let end = set_walk(&rules, &mut parts, &|_| Vec::new(), &mut |_, _, _, _| {
            applied += 1;
            None
        });
        assert_eq!(end, SetWalkEnd::Done);
        assert_eq!(applied, SET_WALK_APPLY_CAP);
    }

    #[test]
    fn the_setter_walk_stops_on_the_application_cap() {
        // Two rules over cap/2 + 1 prims: the first applies in full, the
        // second would carry the walk past the cap and does not run, and the
        // observed value is the count that would have been taken.
        let rules = [
            int(PRIM_NAME),
            text("Capped"),
            int(PRIM_SIZE),
            ListValue::Vector([1.0, 1.0, 1.0]),
        ];
        let mut parts = vec![0u32; (SET_WALK_APPLY_CAP / 2 + 1) as usize];
        let mut log = Vec::new();
        let end = set_walk(&rules, &mut parts, &|_| Vec::new(), &mut recorder(&mut log));
        assert_eq!(
            end,
            SetWalkEnd::Capped {
                observed: SET_WALK_APPLY_CAP + 2,
            }
        );
        assert_eq!(log.len(), (SET_WALK_APPLY_CAP / 2 + 1) as usize);
    }

    #[test]
    fn the_first_rule_past_the_cap_runs_nothing() {
        // A selection larger than the cap refuses on the first rule: nothing
        // applies, and the observed value is the selection's size.
        let rules = [int(PRIM_NAME), text("Never")];
        let mut parts = vec![0u32; (SET_WALK_APPLY_CAP + 1) as usize];
        let mut log = Vec::new();
        let end = set_walk(&rules, &mut parts, &|_| Vec::new(), &mut recorder(&mut log));
        assert_eq!(
            end,
            SetWalkEnd::Capped {
                observed: SET_WALK_APPLY_CAP + 1,
            }
        );
        assert!(log.is_empty());
    }

    #[test]
    fn the_getter_walk_refuses_an_answer_past_the_byte_budget() {
        // 17,000 prims × 2 rules = 34,000 answers: the charge passes
        // script.scene-list-bytes' budget at 16,385 elements and the walk
        // stops there, before the frame has built the rest.
        // The refusing walk reports on `script.scene-list-bytes`, a
        // process-global counter the handler test deltas under the crate's
        // limits lock, so this raiser takes the lock in turn with it.
        let _lock = crate::parcels::limits_lock();
        let rules = [int(PRIM_SIZE), int(PRIM_NAME)];
        let parts: Vec<u32> = (0..17_000).collect();
        let mut log = Vec::new();
        let end = get_walk(&rules, &parts, &|_| Vec::new(), &mut reader(&mut log));
        assert_eq!(end, GetWalkEnd::Refused);
        assert_eq!(log.len(), 16_385);
    }

    #[test]
    fn the_getter_walk_answers_under_the_byte_budget() {
        // The same shape one rule-short of the refusal point answers in full.
        let rules: Vec<ListValue> = (0..800).map(|_| int(PRIM_SIZE)).collect();
        let parts: Vec<u32> = (0..20).collect();
        let mut log = Vec::new();
        let GetWalkEnd::Done(out) =
            get_walk(&rules, &parts, &|_| Vec::new(), &mut reader(&mut log))
        else {
            panic!("the walk refused");
        };
        assert_eq!(log.len(), 800 * 20);
        assert_eq!(out.len(), 800 * 20);
    }

    #[test]
    fn the_getter_walk_charges_the_answers_text_like_the_encoder() {
        // Ten thousand answers of 48 text bytes each: the element charge alone
        // stays under the budget (640,000 of 1,048,576) and the text carries
        // the walk past it, as the encoder's charge does; at 32 bytes the same
        // walk answers in full.
        // The 48-byte walk is a raiser on the process-global
        // `script.scene-list-bytes` counter, so it takes the limits lock the
        // handler test's delta holds, in turn with the other raisers.
        let _lock = crate::parcels::limits_lock();
        let rules: Vec<ListValue> = (0..10_000).map(|_| int(PRIM_SIZE)).collect();
        let parts: Vec<u32> = (0..1).collect();
        let end = get_walk(&rules, &parts, &|_| Vec::new(), &mut |_,
                                                                  _,
                                                                  out: &mut Vec<
            ListValue,
        >| {
            out.push(ListValue::Text(vec![7u8; 48]));
        });
        assert_eq!(end, GetWalkEnd::Refused);
        let GetWalkEnd::Done(out) = get_walk(&rules, &parts, &|_| Vec::new(), &mut |_, _, out| {
            out.push(ListValue::Text(vec![7u8; 32]));
        }) else {
            panic!("the walk refused");
        };
        assert_eq!(out.len(), 10_000);
    }

    #[test]
    fn the_getter_walk_runs_to_exactly_the_read_cap() {
        // Two rules over cap/2 prims whose answers nothing: the reads land on
        // the cap and the walk runs to its end — the byte charge never trips
        // because the reader appends nothing.
        let rules = [int(PRIM_COLOR), int(0), int(PRIM_COLOR), int(0)];
        let parts: Vec<u32> = (0..(GET_WALK_READ_CAP / 2) as u32).collect();
        let mut reads = 0u64;
        let end = get_walk(&rules, &parts, &|_| Vec::new(), &mut |_, _, _| reads += 1);
        assert_eq!(end, GetWalkEnd::Done(Vec::new()));
        assert_eq!(reads, GET_WALK_READ_CAP);
    }

    #[test]
    fn the_getter_walk_stops_on_the_read_cap() {
        // Two rules over cap/2 + 1 prims: the first reads in full, the second
        // would carry the walk past the cap and does not run, and the
        // observed value is the count that would have been taken.
        let rules = [int(PRIM_COLOR), int(0), int(PRIM_COLOR), int(0)];
        let parts: Vec<u32> = (0..(GET_WALK_READ_CAP / 2 + 1) as u32).collect();
        let mut reads = 0u64;
        let end = get_walk(&rules, &parts, &|_| Vec::new(), &mut |_, _, _| reads += 1);
        assert_eq!(
            end,
            GetWalkEnd::Capped {
                observed: GET_WALK_READ_CAP + 2,
            }
        );
        assert_eq!(reads, GET_WALK_READ_CAP / 2 + 1);
    }

    #[test]
    fn the_first_rule_past_the_read_cap_runs_nothing() {
        // A selection larger than the cap refuses on the first rule: nothing
        // reads, and the observed value is the selection's size.
        let rules = [int(PRIM_COLOR), int(0)];
        let parts: Vec<u32> = (0..(GET_WALK_READ_CAP + 1) as u32).collect();
        let mut reads = 0u64;
        let end = get_walk(&rules, &parts, &|_| Vec::new(), &mut |_, _, _| reads += 1);
        assert_eq!(
            end,
            GetWalkEnd::Capped {
                observed: GET_WALK_READ_CAP + 1,
            }
        );
        assert_eq!(reads, 0);
    }

    // ── The conversions ─────────────────────────────────────────────────────

    #[test]
    fn the_element_text_carries_the_net_to_string_forms() {
        assert_eq!(element_to_string(&int(42)).as_deref(), Some("42"));
        assert_eq!(element_to_string(&int(-7)).as_deref(), Some("-7"));
        assert_eq!(
            element_to_string(&ListValue::Float(2.5)).as_deref(),
            Some("2.5")
        );
        assert_eq!(
            element_to_string(&text("PPText")).as_deref(),
            Some("PPText")
        );
        assert_eq!(
            element_to_string(&ListValue::Vector([1.5, -2.0, 0.25])).as_deref(),
            Some("<1.5, -2, 0.25>")
        );
        assert_eq!(
            element_to_string(&ListValue::Rotation([0.0, 0.0, 1.0, 0.0])).as_deref(),
            Some("<0, 0, 1, 0>")
        );
        assert_eq!(
            element_to_string(&ListValue::Null),
            None,
            "the null element is the engine-unreachable shape"
        );
        assert_eq!(
            element_to_string(&ListValue::List(Vec::new())),
            None,
            "the list element is the engine-unreachable shape"
        );
    }

    #[test]
    fn the_key_element_renders_as_the_dashed_uuid() {
        let bytes = [
            0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
            0xcd, 0xef,
        ];
        assert_eq!(
            element_to_string(&ListValue::Key(bytes.to_vec())).as_deref(),
            Some("01234567-89ab-cdef-0123-456789abcdef")
        );
    }

    #[test]
    fn the_alpha_conversion_carries_convert_to_double() {
        assert_eq!(alpha_to_f64(&ListValue::Float(0.75)), Some(0.75));
        assert_eq!(alpha_to_f64(&int(1)), Some(1.0));
        assert_eq!(alpha_to_f64(&text("0.5")), Some(0.5));
        assert_eq!(alpha_to_f64(&text(" 5 ")), Some(5.0));
        assert_eq!(alpha_to_f64(&text("1,024")), Some(1024.0));
        assert_eq!(alpha_to_f64(&ListValue::Null), Some(0.0));
        // The parse the pin's catch refuses.
        assert_eq!(alpha_to_f64(&text("abc")), None);
        assert_eq!(alpha_to_f64(&text("")), None);
        assert_eq!(alpha_to_f64(&text("1e")), None);
        assert_eq!(alpha_to_f64(&text("-Infinity")), None);
        // The words the parse answers.
        assert!(alpha_to_f64(&text("NaN")).is_some_and(|d| d.is_nan()));
        assert!(alpha_to_f64(&text("∞")).is_some_and(|d| d.is_infinite()));
        // Q877's split, at the one choke point every prim-parameter float
        // text reads: the word arm carries the nineteen code points
        // `str::trim` takes and the digit arm refuses them, which the
        // `convert-numbers` recording carries at both ends of that line.
        assert!(alpha_to_f64(&text("\u{202f}∞")).is_some_and(|d| d.is_infinite()));
        assert!(alpha_to_f64(&text("NaN\u{202f}")).is_some_and(|d| d.is_nan()));
        assert_eq!(alpha_to_f64(&text("\u{202f}5")), None);
        // The casts the pin's catch refuses.
        assert_eq!(alpha_to_f64(&ListValue::Vector([0.0; 3])), None);
        assert_eq!(
            alpha_to_f64(&ListValue::Rotation([0.0, 0.0, 0.0, 1.0])),
            None
        );
    }

    #[test]
    fn the_code_conversion_carries_convert_to_int32() {
        assert_eq!(get_code(&int(7)), Some(7));
        assert_eq!(get_code(&ListValue::Float(7.6)), Some(8));
        // Ties to even, as Convert.ToInt32 rounds.
        assert_eq!(get_code(&ListValue::Float(2.5)), Some(2));
        assert_eq!(get_code(&ListValue::Float(3.5)), Some(4));
        assert_eq!(get_code(&text("7")), Some(7));
        assert_eq!(get_code(&ListValue::Null), Some(0));
        // The refusals: the unparseable, the out-of-range, the non-numeric.
        assert_eq!(get_code(&text("abc")), None);
        assert_eq!(get_code(&ListValue::Float(f64::INFINITY as f32)), None);
        assert!(get_code(&ListValue::Float(f32::NAN)).is_none());
        assert_eq!(get_code(&ListValue::Float(1e20)), None);
        assert_eq!(get_code(&ListValue::Vector([1.0, 0.0, 0.0])), None);
        assert_eq!(get_code(&ListValue::Rotation([0.0, 0.0, 0.0, 1.0])), None);
        assert_eq!(get_code(&text("99999999999999")), None);
    }

    // ── The name cap ────────────────────────────────────────────────────────

    #[test]
    fn the_name_cap_cuts_at_sixty_three_utf16_units() {
        let long = "0".repeat(70);
        assert_eq!(cap_prim_name(&long).chars().count(), 63);
        let exact = "0".repeat(63);
        assert_eq!(cap_prim_name(&exact), exact);
        let short = "PPName";
        assert_eq!(cap_prim_name(short), short);
        // Two-byte characters are one unit each: forty of them fit whole.
        let mb = "é".repeat(40);
        assert_eq!(cap_prim_name(&mb), mb);
    }

    #[test]
    fn the_name_cap_answers_the_replacement_character_for_a_split_astral() {
        // Sixty-two BMP units then an astral character: the pin's
        // Substring(0, 63) keeps the high surrogate alone, which the UTF-8
        // encoder answers with one replacement character.
        let mut name = "a".repeat(62);
        name.push('😀');
        name.push('b');
        let capped = cap_prim_name(&name);
        assert_eq!(capped, format!("{}\u{FFFD}", "a".repeat(62)));
        // Sixty-three units exactly: no character is split, and nothing is
        // added.
        let exact = format!("{}😀", "a".repeat(61));
        assert_eq!(cap_prim_name(&exact), exact);
    }

    // ── The two text-shaped readers ────────────────────────────────────────

    #[test]
    fn rule_text_takes_both_text_shaped_tags_and_refuses_the_other_five() {
        // The pin's `is not string` over one rule value (8291 and 20057 at
        // Pin10). Phlox boxes an LSL key as the string it carries, so the
        // `Key` tag answers the dashed text and is not a refusal — which is
        // the whole reason `PRIM_COLLISION_SOUND`'s read answers type 4 and
        // not type 3.
        let key = Uuid::parse_str("9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35").unwrap();
        assert_eq!(rule_text(&text("box")).as_deref(), Some("box"));
        assert_eq!(
            rule_text(&ListValue::Key(key.as_bytes().to_vec())).as_deref(),
            Some("9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35")
        );
        // The empty string is a string: `PRIM_COLLISION_SOUND`'s suppress, and
        // the refusals below are the type test and not a length test.
        assert_eq!(rule_text(&text("")).as_deref(), Some(""));
        // The five the pin's pattern test refuses, each of which the rule
        // skips and leaves the stored value standing.
        assert_eq!(rule_text(&int(1)), None);
        assert_eq!(rule_text(&ListValue::Float(1.0)), None);
        assert_eq!(rule_text(&ListValue::Vector([0.0; 3])), None);
        assert_eq!(rule_text(&ListValue::Rotation([0.0, 0.0, 0.0, 1.0])), None);
        assert_eq!(rule_text(&ListValue::List(vec![int(1)])), None);
        assert_eq!(rule_text(&ListValue::Null), None);
    }

    #[test]
    fn rule_text_carries_a_key_the_engine_would_never_box_as_its_own_bytes() {
        // A `Key` whose bytes are not a UUID has no box the pin's engine
        // produces; `key_to_string` crosses it as its own lossy bytes rather
        // than refusing, so the strict reader stays the type test alone.
        assert_eq!(
            rule_text(&ListValue::Key(b"not-a-key".to_vec())).as_deref(),
            Some("not-a-key")
        );
    }
}
