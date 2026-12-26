// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// rot-first.txt: P4.F1.4's rotation cases (Q338, the first half): one llSay line
// per case, the case name and the five-digit text of (string)(expr), for the
// eight Phlox lines the row ports. rot-first.lsl is the script and
// rot-first-cases.txt the name and expression of every line, from the same list.
// The Rust compare in crates/ferroan-scripting/tests/expr_rot.rs replays each
// case on the Ferroan engine and reads the same text back. The set is named
// rot-first because origin/main's rot set is P4.F1.5's (Q339, the ll half); the
// two record different functions and different text, so they are two sets.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class RotFirstSet : RecordingSet
    {
        public override string Name => "rot-first";

        public override string Record(string revision, bool yengine) =>
            RunSaidCases(revision, yengine, "rot-first", RotFirstScript(), RotFirstCases.Length);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("rot-first.lsl", RotFirstScript()), ("rot-first-cases.txt", RotFirstCasesText()) };
    }

    // ── Rotation, first half (P4.F1.4) ───────────────────────────────────────

    // The P4.F1.4 rotation cases (Q338), from the pure-function plan's F1.4
    // row: identity, a 90-degree turn about Z, a zero quaternion into
    // llRot2Euler, Euler of the zero vector, axes that are not orthonormal
    // (and the trace branches of llAxes2Rot), llRotBetween of two zero
    // vectors, of a pair whose cross product has a NaN X, of the pair whose
    // cross overflows to an infinite X — the reachable NaN-axis branch of
    // LSLSystemAPI.cs 1470 — and of two parallel vectors, and llAxisAngle2Rot
    // of a zero axis. Each line says the case
    // name and (string)(expr); the text is the five-digit vector or rotation
    // form, Vector3ToStringWith5FractionalDigits and
    // QuaternionToStringWith5FractionalDigits (Encoding.cs 140-152 at Pin10).
    //
    // Three llRot2Euler cases say the result plus <0.0, 0.0, 0.0>. Their X
    // angle is Math.Atan2(-0.0, 1.0), which is -0.0 on .NET 10, and the two
    // engines' five-digit casts differ on a zero that keeps its sign: Phlox
    // strips the minus of a value that rounds to zero (Encoding.Fixed), the
    // engine keeps it (llsl.cpp neg_zero, measured in Q335). Adding the zero
    // vector normalizes -0 to +0 in IEEE arithmetic on both engines, so the
    // text matches and the other components are unchanged; docs/found/
    // Q338.md records this the way docs/found/Q335.md records its two pi/2
    // forms.
    //
    // rotbetween_nan_cross squares 1e30: the products overflow float32 to
    // infinity, the cross product's X is infinity minus infinity, which is
    // NaN, and the angle's dot product over its magnitude product is NaN
    // over NaN. Both engines answer <NaN, NaN, NaN, NaN>. The literal 1e30
    // stays inside float32, so the pin's compiler accepts it; TB309 blocks
    // only literals that saturate to an infinity.
    //
    // The first zero literal in the script is the <0, 0, 0, 0> of the first
    // case, so the pin's constant-pool dedup (TB310) gives every zero in the
    // script the +0 sign the one-case replay scripts have.
    private static readonly (string Name, string Expr)[] RotFirstCases =
    {
        ("rot2euler_zero_quat", "llRot2Euler(<0, 0, 0, 0>) + <0.0, 0.0, 0.0>"),
        ("rot2euler_identity", "llRot2Euler(<0, 0, 0, 1>) + <0.0, 0.0, 0.0>"),
        ("rot2euler_x90", "llRot2Euler(llEuler2Rot(<1.5707963267948966, 0.0, 0.0>))"),
        ("rot2euler_z90", "llRot2Euler(<0, 0, 0.7071067811865476, 0.7071067811865476>) + <0.0, 0.0, 0.0>"),
        ("rot2euler_180diag", "llRot2Euler(<0.7071067811865476, 0.7071067811865476, 0, 0>)"),
        ("rot2euler_m0", "llRot2Euler(<0.5, 0.5, 0, 0>)"),
        ("rot2euler_ypole", "llRot2Euler(<0, 0.7071067811865476, 0, 0.7071067811865476>) + <0.0, 0.0, 0.0>"),
        ("euler2rot_zero", "llEuler2Rot(<0, 0, 0>)"),
        ("euler2rot_z90", "llEuler2Rot(<0, 0, 1.5707963267948966>)"),
        ("axes2rot_unit", "llAxes2Rot(<1, 0, 0>, <0, 1, 0>, <0, 0, 1>)"),
        ("axes2rot_scaled", "llAxes2Rot(<2, 0, 0>, <0, 1, 0>, <0, 0, 1>)"),
        ("axes2rot_180y", "llAxes2Rot(<-1, 0, 0>, <0, 1, 0>, <0, 0, -1>)"),
        ("axes2rot_xbranch", "llAxes2Rot(<0.9, 0, 0>, <0, -0.5, 0>, <0, 0, -0.5>)"),
        ("axes2rot_zbranch", "llAxes2Rot(<0.8, 0, 0>, <0, -1.7, 0>, <0, 0, 0.8>)"),
        ("fwd_identity", "llRot2Fwd(<0, 0, 0, 1>)"),
        ("fwd_z90", "llRot2Fwd(<0, 0, 0.7071067811865476, 0.7071067811865476>)"),
        ("left_identity", "llRot2Left(<0, 0, 0, 1>)"),
        ("left_z90", "llRot2Left(<0, 0, 0.7071067811865476, 0.7071067811865476>)"),
        ("up_identity", "llRot2Up(<0, 0, 0, 1>)"),
        ("up_z90", "llRot2Up(<0, 0, 0.7071067811865476, 0.7071067811865476>)"),
        ("rotbetween_zero_pair", "llRotBetween(<0, 0, 0>, <0, 0, 0>)"),
        ("rotbetween_parallel", "llRotBetween(<1, 0, 0>, <2, 0, 0>)"),
        ("rotbetween_nan_cross", "llRotBetween(<1e30, 1e30, 1e30>, <1e30, 1e30, 1e30>)"),
        ("rotbetween_inf_cross", "llRotBetween(<0, 1e30, 0>, <0, 0, 1e30>)"),
        ("axisangle_zero_axis", "llAxisAngle2Rot(<0, 0, 0>, 1.5707963267948966)"),
        ("axisangle_z90", "llAxisAngle2Rot(<0, 0, 1>, 1.5707963267948966)"),
    };

    /// <summary>The F1.4 script: one llSay line per case, in list order.</summary>
    private static string RotFirstScript()
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in RotFirstCases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + (string)(").Append(expr).Append("));\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>rot-first-cases.txt: the case name and expression of every said line, tab separated.</summary>
    private static string RotFirstCasesText()
    {
        var sb = new StringBuilder();
        foreach (var (name, expr) in RotFirstCases)
        {
            sb.Append(name).Append('\t').Append(expr).Append('\n');
        }
        return sb.ToString();
    }
}
