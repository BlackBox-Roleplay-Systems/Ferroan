// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// expr-bits.txt: the float32 bits of the twelve cases the Q335 reviews name
// (Q335's fix round), from direct calls to the pinned Phlox methods — no scene
// and no script. The recording's second line names the platform the bits were
// taken on: the hardware sqrt's NaN sign is the platform's and the .NET build's,
// so the tool keeps the committed file and skips its comparison on any other
// host (`PlatformRecorded`). crates/ferroan-scripting/tests/expr_math.rs
// matches the bits through the scheduled entry on Linux x86-64.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ExprBitsSet : RecordingSet
    {
        public override string Name => "expr-bits";

        public override string Record(string revision, bool yengine) => RunExprBits(revision);

        // The recording's bits belong to the host that took them, so the tool
        // guards this file on any other one.
        public override bool PlatformRecorded => true;
    }

    // ── The float32 bits of the twelve review cases (P4.F1.1) ────────────────

    // The twelve cases the Q335 reviews name, as the float32 bits the pinned
    // Phlox methods return (expr-bits.txt). The calls are direct and the
    // instance uninitialized: the bodies at LSLSystemAPI.cs 1365-1383 are
    // pure (float)Math.X expressions and touch no instance state. The bits
    // are the review's evidence: llSqrt(-1) is the sign-set NaN 0xffc00000
    // the hardware sqrt returns, llLog and llLog10 pass a NaN argument's
    // sign through, llPow(-1, both infinities) is 1, and the two pi/2 pole
    // cases pin llCos and llTan by value where the said text reaches them
    // only through the arithmetic forms the engine's (string) cast forces
    // (docs/found/Q335.md). The Rust compare matches them through the
    // scheduled entry on Linux x86-64 (docs/found/Q335.md).
    private static readonly (string Name, Func<Phlox.ScriptEngine.ILSLSystemAPI, float> Call)[]
        ExprBitCases =
    {
        ("sqrt_neg", api => api.llSqrt(-1.0f)),
        ("log_neg", api => api.llLog(-1.0f)),
        ("log10_neg", api => api.llLog10(-1.0f)),
        ("acos_out", api => api.llAcos(2.0f)),
        ("asin_out", api => api.llAsin(-2.0f)),
        ("log_zero", api => api.llLog(0.0f)),
        ("log_nan", api => api.llLog(SignSetNaN)),
        ("log10_nan", api => api.llLog10(SignSetNaN)),
        ("pow_neg1_inf", api => api.llPow(-1.0f, float.PositiveInfinity)),
        ("pow_neg1_ninf", api => api.llPow(-1.0f, float.NegativeInfinity)),
        ("cos_pi2", api => api.llCos(1.5707963267948966f)),
        ("tan_pi2", api => api.llTan(1.5707963267948966f)),
    };

    // The NaN argument of log_nan and log10_nan: the sign-set quiet NaN
    // (float32 0xffc00000), the one llSqrt(-1) returns on x86-64. A plain
    // static field, so the JIT reads it at run time and cannot fold the call.
    private static float SignSetNaN = BitConverter.UInt32BitsToSingle(0xffc00000u);

    // Cases whose NaN sign belongs to the .NET build, not to the pin: they
    // are written as "nan" when the result is a NaN, and as bits otherwise.
    // Math.Log calls the platform log. Microsoft's Linux builds of .NET 10
    // link libcoreclr against log@GLIBC_2.2.5, the SVID compat wrapper,
    // which answers a negative argument with the positive NaN 0x7fc00000;
    // a runtime built against a current glibc (Arch's dotnet-runtime) binds
    // log@GLIBC_2.29, which answers with the sign-set 0xffc00000. The glibc
    // (2.44), the CPU and the pin were the same on the two hosts measured
    // (docs/found/Q335.md).
    private static readonly HashSet<string> BuildDependentNaNSign = new() { "log_neg" };

    /// <summary>
    /// expr-bits.txt: the pin, the platform and one case name with its
    /// lowercase hex float32 bits per case, in list order ("nan" for a NaN
    /// in BuildDependentNaNSign). No scene is started.
    /// </summary>
    private static string RunExprBits(string revision)
    {
        var api = (Phlox.ScriptEngine.ILSLSystemAPI)RuntimeHelpers.GetUninitializedObject(
            typeof(Phlox.ScriptEngine.LSLSystemAPI));
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "platform " + HostPlatform());
        foreach (var (name, call) in ExprBitCases)
        {
            float value = call(api);
            string bits = BuildDependentNaNSign.Contains(name) && float.IsNaN(value)
                ? "nan"
                : BitConverter.SingleToUInt32Bits(value).ToString("x8");
            Line(sb, name + " " + bits);
        }
        return sb.ToString();
    }
}
