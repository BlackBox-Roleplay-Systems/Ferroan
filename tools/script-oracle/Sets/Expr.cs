// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// expr.txt: P4.F1.1's (Q335) math cases: one llSay line per case, the case name
// and the six-digit text of (string)(expr), for the twelve Phlox lines the row
// ports. expr.lsl is the script and expr-cases.txt the name and expression of
// every line, from the same list. The Rust compare in
// crates/ferroan-scripting/tests/expr_math.rs replays each case on the Ferroan
// engine and reads the same text back.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ExprSet : RecordingSet
    {
        public override string Name => "expr";

        public override string Record(string revision, bool yengine) => RunExpr(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("expr.lsl", ExprScript()), ("expr-cases.txt", ExprCasesText()) };
    }

    // ── Math (P4.F1.1) ───────────────────────────────────────────────────────

    // The P4.F1.1 math cases (Q335), from the pure-function plan's F1.1 row:
    // 0, a small angle, pi/2, a value outside the domain, NaN, both
    // infinities, llPow(0, 0), llPow(0, -1), llPow of a negative base with a
    // fractional exponent, llPow(-1, both infinities), and llAbs of 0, of a
    // negative, and of -2147483648. Each line says the case name and
    // (string)(expr); the text is the six-digit form of the float32 result,
    // or an integer for llAbs.
    //
    // llPow(-1, +-inf) pins the one engine difference the recording would
    // otherwise miss: the engine's own Pow builtin (VM/src/lll.cpp 718-722)
    // maps a base of -1 with an infinite exponent to NaN, while Phlox is the
    // plain (float)Math.Pow (LSLSystemAPI.cs 1370), which .NET 10 and the
    // C99 libm both give 1. Ferroan replaces the builtin (executor.cpp
    // ll_pow), so a port that returned NaN there would say NaN where the
    // recording says 1.000000 and fail the replay.
    //
    // The two pi/2 results whose own text the two engines format differently
    // are said as arithmetic on the float32 result instead, which the plan
    // allows when both ports use the same formula: cos(pi/2) is -4.371139E-08,
    // which rounds to zero, and Phlox's Encoding.Fixed strips the sign of a
    // value that rounds to zero while the engine's (string) cast keeps it;
    // tan(pi/2) is -22877332, nine significant digits, and the engine's
    // (string) cast rounds to seven (SingleDefPrecision in the pin's
    // mono_floats.cpp) while Phlox writes the exact digits. docs/found/Q335.md
    // records both. The scaled and summed forms say the same raw values in
    // text both engines format identically.
    //
    // The infinity arguments are made at run time, not written as literals:
    // the pin's Phlox compiler cannot compile a float literal that saturates
    // to an infinity (GenVisitor.FormatFloat writes "Infinity"/"-Infinity",
    // which the assembler's FLOAT token cannot read, and the whole script is
    // refused), so llPow(0.0,-1.0) is the +infinity and llLog(0.0) the
    // -infinity. TRANQUILLITY_BUGS.md records the compiler limit (TB309).
    //
    // The sign of a zero literal is the sign of the first zero literal in
    // the whole script: the pin's compiler dedups its constant pool with
    // List.IndexOf, whose float Equals holds -0.0 and 0.0 to be one value
    // (TRANQUILLITY_BUGS.md, TB310). The first zero here is llSin(0.0)'s,
    // so every zero literal in the script is +0.0 once compiled, and
    // atan2_neg0_neg0 makes its -0.0 at run time, 0.0 * -1.0, which the
    // dedup cannot touch and which both engines compute the same way.
    // fabs_neg_zero keeps its -0.0 literal: llFabs gives +0.0 from either
    // sign, and Encoding.Fixed strips the sign of a value that rounds to
    // zero, so both sides say 0.000000 whatever the pool does.
    private static readonly (string Name, string Expr)[] ExprCases =
    {
        ("sin_zero", "llSin(0.0)"),
        ("sin_half", "llSin(0.5)"),
        ("sin_pi2", "llSin(1.5707963267948966)"),
        ("sin_pos_inf", "llSin(llPow(0.0,-1.0))"),
        ("sin_neg_inf", "llSin(llLog(0.0))"),
        ("sin_nan", "llSin(llSqrt(-1.0))"),
        ("cos_zero", "llCos(0.0)"),
        ("cos_one", "llCos(1.0)"),
        ("cos_pos_inf", "llCos(llPow(0.0,-1.0))"),
        ("cos_pi2_scaled", "llCos(1.5707963267948966) * 1.0e7"),
        ("tan_zero", "llTan(0.0)"),
        ("tan_one", "llTan(1.0)"),
        ("tan_pi2_sum", "llTan(1.5707963267948966) + 22877332.0"),
        ("atan2_one_one", "llAtan2(1.0,1.0)"),
        ("atan2_inf_inf", "llAtan2(llPow(0.0,-1.0),llPow(0.0,-1.0))"),
        ("atan2_inf_ninf", "llAtan2(llPow(0.0,-1.0),llLog(0.0))"),
        ("atan2_neg0_neg0", "llAtan2(0.0 * -1.0,0.0 * -1.0)"),
        ("sqrt_zero", "llSqrt(0.0)"),
        ("sqrt_two", "llSqrt(2.0)"),
        ("sqrt_neg", "llSqrt(-1.0)"),
        ("sqrt_inf", "llSqrt(llPow(0.0,-1.0))"),
        ("pow_two_ten", "llPow(2.0,10.0)"),
        ("pow_half_two", "llPow(0.5,2.0)"),
        ("pow_zero_zero", "llPow(0.0,0.0)"),
        ("pow_zero_neg1", "llPow(0.0,-1.0)"),
        ("pow_neg_frac", "llPow(-2.0,0.5)"),
        ("pow_neg1_inf", "llPow(-1.0,llPow(0.0,-1.0))"),
        ("pow_neg1_ninf", "llPow(-1.0,llLog(0.0))"),
        ("acos_one", "llAcos(1.0)"),
        ("acos_half", "llAcos(0.5)"),
        ("acos_out", "llAcos(2.0)"),
        ("asin_half", "llAsin(0.5)"),
        ("asin_neg_one", "llAsin(-1.0)"),
        ("asin_out", "llAsin(-2.0)"),
        ("log_one", "llLog(1.0)"),
        ("log_e", "llLog(2.7182817)"),
        ("log_zero", "llLog(0.0)"),
        ("log_neg", "llLog(-1.0)"),
        ("log_inf", "llLog(llPow(0.0,-1.0))"),
        ("log10_100", "llLog10(100.0)"),
        ("log10_1000", "llLog10(1000.0)"),
        ("log10_zero", "llLog10(0.0)"),
        ("log10_neg", "llLog10(-1.0)"),
        ("fabs_neg", "llFabs(-2.5)"),
        ("fabs_neg_zero", "llFabs(-0.0)"),
        ("abs_zero", "llAbs(0)"),
        ("abs_neg", "llAbs(-5)"),
        ("abs_min", "llAbs(-2147483648)"),
    };

    /// <summary>The F1.1 script: one llSay line per case, in list order.</summary>
    private static string ExprScript()
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in ExprCases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + (string)(").Append(expr).Append("));\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>expr-cases.txt: the case name and expression of every said line, tab separated.</summary>
    private static string ExprCasesText()
    {
        var sb = new StringBuilder();
        foreach (var (name, expr) in ExprCases)
        {
            sb.Append(name).Append('\t').Append(expr).Append('\n');
        }
        return sb.ToString();
    }

    // ── The P4.F1.1 math cases ──────────────────────────────────────────────

    private static string RunExpr(string revision, bool yengine) =>
        RunSaidCases(revision, yengine, "expr", ExprScript(), ExprCases.Length);
}
