// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: GPL-3.0-or-later

// The script oracle (P4.19). A real Phlox engine on a Tranquillity test scene,
// through the pin's Tests/InWorldz.Phlox.Tests/SchedulerHarness.cs, with DoWork
// pumped by hand. It records five runs:
//
//   default.txt  Constants.DefaultScriptText rezzed in one prim: the events
//                the script ran, what it said, the chat each viewer got from
//                the pin's ChatModule, and the datagram the pin's
//                LLClientView.SendChatMessage makes of each of those calls.
//   flood.txt    A script asleep in state_entry, then 70 posts (touch_start
//                mixed with timer and on_rez): which posts were queued, which
//                were dropped, and the queue the script is left with.
//   expr.txt     The P4.F1.1 math cases (Q335): one llSay line per case, the
//                case name and the six-digit text of (string)(expr). The Rust
//                compare replays each case on the Ferroan engine and reads the
//                same text back. expr.lsl is the script and expr-cases.txt the
//                name and expression of every line, from the same list.
//   reset.txt    P4.19g's four runs on a hand-driven engine clock (Clock
//                .SetSourceForTesting): a state change posts state_exit then
//                state_entry and clears the queue and the listens, a timer is
//                re-armed only when the new state has timer(), a reset does not
//                keep globals, and the sixth reset in one clock second sleeps
//                5 s. reset.lsl holds the four scripts, each after a
//                "// == <name> ==" marker line. Every run's event list is the
//                completed events in order; a timer handler is captured as it
//                runs, inside the pass that woke it (EventTap's post hook).
//   expr-bits.txt The float32 bits of the ten cases the Q335 reviews name
//                (Q335 fix): the eight out-of-domain and infinity cases and
//                the two pi/2 pole cases the said text cannot pin, direct
//                calls to the pinned Phlox methods, no scene and no script.
//                The Rust compare matches them through the scheduled entry on
//                Linux x86-64, the platform the review compares bits on.
//   rot.txt      The P4.F1.4 rotation cases (Q338): one llSay line per case,
//                the case name and the five-digit vector or rotation text of
//                (string)(expr). rot.lsl and rot-cases.txt come from the same
//                list, as for expr.
//   rot-bits-sse41.txt and
//   rot-bits-scalar.txt
//                The float32 bits of the twenty-four rotation cases (Q338
//                fix): every component of the Vector3 or Quaternion the
//                pinned Phlox methods return, direct calls, no scene and no
//                script — one file per arithmetic path the pin's
//                Sse41.IsSupported branch decides. The five-digit said text
//                cannot see an ulp, so these are what make the port's
//                summation orders and its divide-versus-reciprocal
//                normalize checkable, and they pin the -0 X angle the
//                summed text cases hide. Each file's second line records
//                the arithmetic path it recorded (sse41 or scalar); generate
//                writes the file of the path this host answers and keeps the
//                other committed file, and verify compares the host's file
//                byte for byte and checks the other file's header. The
//                scalar file was recorded under qemu-x86_64 user-mode
//                emulation with a core2duo CPU, which answers
//                Sse41.IsSupported false the way an SSE4.1-less host does
//                (docs/found/Q338.md). The Rust compare matches them through
//                the scheduled entry on Linux x86-64.
//
// digest.txt is SHA-256 of default.txt, flood.txt, expr.txt, reset.txt and
// rot.txt joined.
// expr-bits.txt and the two rot-bits files are not in the digest; verify
// compares the files of this host's paths byte for byte. expr-bits.txt's
// second line records the platform it was taken on (linux-x86_64): the
// hardware sqrt's NaN sign is the platform's, so on another platform
// generate keeps the committed file and verify skips the comparison.
// --bits-only runs just the rotation bits recording, for a host or an
// emulator that cannot run the scene recordings — the QEMU run above.
// --yengine stands YEngine up first, as a region running both engines does;
// the files must not change.

using System.Collections;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Intrinsics.X86;
using System.Security.Cryptography;
using System.Text;
using InWorldz.Phlox.Tests;
using InWorldz.Phlox.Types;
using InWorldz.Phlox.VM;
using Nini.Config;
using OpenMetaverse;
using Phlox.ScriptEngine;
using OpenSim.Framework;
using OpenSim.Region.ClientStack.LindenUDP;
using OpenSim.Region.CoreModules.Avatar.Chat;
using OpenSim.Region.Framework.Scenes;
using OpenSim.Tests.Common;
using TokenBucket = OpenSim.Region.ClientStack.LindenUDP.TokenBucket;

namespace Ferroan.ScriptOracle;

internal static class Program
{
    // The fields the Rust compare places its prim and viewers with.
    private static readonly UUID Source = new("00000000-0000-0000-0000-000000001111");
    private static readonly UUID Owner = new("00000000-0000-0000-0000-000000002222");
    private static readonly UUID NearId = new("00000000-0000-0000-0000-000000003333");
    private static readonly UUID FarId = new("00000000-0000-0000-0000-000000004444");
    private const string PrimName = "Prim";
    private static readonly Vector3 PrimAt = new(12.5f, 40f, 23f);
    private static readonly Vector3 NearAt = new(12.5f, 50f, 23f);
    private static readonly Vector3 FarAt = new(100f, 200f, 23f);

    private const string FloodScript =
        "default\n{\n    state_entry()\n    {\n        llSleep(600.0);\n    }\n"
        + "    touch_start(integer n)\n    {\n    }\n"
        + "    timer()\n    {\n    }\n"
        + "    on_rez(integer p)\n    {\n    }\n}\n";

    // The flood: 70 posts while the script sleeps. 63 touch_start and one
    // timer fill the queue to 64. The next touch_start meets a queue of
    // exactly 64; then on_rez, touch_start and timer go on past it.
    private static readonly (SupportedEventList.Events Type, int Count)[] FloodPosts =
    {
        (SupportedEventList.Events.TOUCH_START, 30),
        (SupportedEventList.Events.TIMER, 1),
        (SupportedEventList.Events.TOUCH_START, 33),
        (SupportedEventList.Events.TOUCH_START, 1),
        (SupportedEventList.Events.ON_REZ, 1),
        (SupportedEventList.Events.TOUCH_START, 2),
        (SupportedEventList.Events.TIMER, 1),
        (SupportedEventList.Events.TOUCH_START, 1),
    };

    // ── Reset and state change (P4.19g) ───────────────────────────────────────

    // The four scripts the reset run drives, in order. Each is compiled on its own;
    // reset.lsl holds them one after another behind a "// == <name> ==" marker line.
    private static readonly (string Name, string Source)[] ResetScripts =
    {
        ("state-change",
            "default {\n"
            + "    state_entry() {\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "        llSay(0, \"entry\");\n"
            + "        llSleep(30.0);\n"
            + "    }\n"
            + "    touch_start(integer n) {\n"
            + "        llSay(0, \"touched\");\n"
            + "        state quiet;\n"
            + "    }\n"
            + "    state_exit() {\n"
            + "        llSay(0, \"exit\");\n"
            + "    }\n"
            + "}\n"
            + "state quiet {\n"
            + "    state_entry() {\n"
            + "        llSay(0, \"quiet\");\n"
            + "    }\n"
            + "}\n"),
        ("timer",
            "default {\n"
            + "    state_entry() {\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "        llSetTimerEvent(0.2);\n"
            + "        llSay(0, \"entry\");\n"
            + "    }\n"
            + "    timer() {\n"
            + "        llSay(0, \"tick\");\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:keep\") state withtimer;\n"
            + "        else if (m == \"d:drop\") state notimer;\n"
            + "    }\n"
            + "}\n"
            + "state withtimer {\n"
            + "    state_entry() {\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "        llSay(0, \"withtimer\");\n"
            + "    }\n"
            + "    timer() {\n"
            + "        llSay(0, \"tick\");\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:drop\") state notimer;\n"
            + "    }\n"
            + "}\n"
            + "state notimer {\n"
            + "    state_entry() {\n"
            + "        llSay(0, \"notimer\");\n"
            + "    }\n"
            + "}\n"),
        ("globals-reset",
            "integer gCount;\n"
            + "default {\n"
            + "    state_entry() {\n"
            + "        llSay(0, \"entry g \" + (string)gCount);\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:set\") {\n"
            + "            gCount = 42;\n"
            + "            llSay(0, \"set 42\");\n"
            + "        } else if (m == \"d:go\") {\n"
            + "            llSay(0, \"busy\");\n"
            + "            llSleep(1.0);\n"
            + "            llResetScript();\n"
            + "        }\n"
            + "    }\n"
            + "    touch_start(integer n) {\n"
            + "        llSay(0, \"touched\");\n"
            + "    }\n"
            + "}\n"),
        ("reset-storm",
            "default {\n"
            + "    state_entry() {\n"
            + "        llSay(0, \"entry\");\n"
            + "        llListen(7, \"\", NULL_KEY, \"\");\n"
            + "    }\n"
            + "    listen(integer c, string n, key k, string m) {\n"
            + "        if (m == \"d:reset\") llResetScript();\n"
            + "    }\n"
            + "}\n"),
    };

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
    // plain (float)Math.Pow (LSLSystemAPI.cs 1371), which .NET 10 and the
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
    // -infinity. TRANQUILLITY_BUGS.md records the compiler limit (TB253).
    //
    // The sign of a zero literal is the sign of the first zero literal in
    // the whole script: the pin's compiler dedups its constant pool with
    // List.IndexOf, whose float Equals holds -0.0 and 0.0 to be one value
    // (TRANQUILLITY_BUGS.md, TB255). The first zero here is llSin(0.0)'s,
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

    // The ten cases the Q335 reviews name, as the float32 bits the pinned
    // Phlox methods return (expr-bits.txt). The calls are direct and the
    // instance uninitialized: the bodies at LSLSystemAPI.cs 1365-1383 are
    // pure (float)Math.X expressions and touch no instance state. The bits
    // are the review's evidence: llSqrt(-1) is the sign-set NaN 0xffc00000
    // the hardware sqrt returns, llLog(-1) is the positive NaN 0x7fc00000
    // .NET's Math.Log answers a negative argument with, llPow(-1, both
    // infinities) is 1, and the two pi/2 pole cases pin llCos and llTan by
    // value where the said text reaches them only through the arithmetic
    // forms the engine's (string) cast forces (docs/found/Q335.md). The
    // Rust compare matches them through the scheduled entry on Linux
    // x86-64 (docs/found/Q335.md).
    private static readonly (string Name, Func<Phlox.ScriptEngine.ILSLSystemAPI, float> Call)[]
        ExprBitCases =
    {
        ("sqrt_neg", api => api.llSqrt(-1.0f)),
        ("log_neg", api => api.llLog(-1.0f)),
        ("log10_neg", api => api.llLog10(-1.0f)),
        ("acos_out", api => api.llAcos(2.0f)),
        ("asin_out", api => api.llAsin(-2.0f)),
        ("log_zero", api => api.llLog(0.0f)),
        ("pow_neg1_inf", api => api.llPow(-1.0f, float.PositiveInfinity)),
        ("pow_neg1_ninf", api => api.llPow(-1.0f, float.NegativeInfinity)),
        ("cos_pi2", api => api.llCos(1.5707963267948966f)),
        ("tan_pi2", api => api.llTan(1.5707963267948966f)),
    };

    /// <summary>
    /// expr-bits.txt: the pin and one case name with the ten lowercase hex
    /// float32 bits, in list order. No scene is started.
    /// </summary>
    /// <summary>
    /// This host in the form the bits recording names it. The hardware
    /// sqrt's NaN sign is the platform's — .NET's Math.Sqrt is the hardware
    /// sqrt with no domain check — so expr-bits.txt records where it was
    /// taken and the tool guards that file on any other platform.
    /// </summary>
    private static string HostPlatform()
    {
        string os = RuntimeInformation.IsOSPlatform(OSPlatform.Linux)
            ? "linux"
            : RuntimeInformation.IsOSPlatform(OSPlatform.OSX)
                ? "osx"
                : RuntimeInformation.IsOSPlatform(OSPlatform.Windows)
                    ? "windows"
                    : RuntimeInformation.OSDescription;
        string arch = RuntimeInformation.OSArchitecture switch
        {
            Architecture.X64 => "x86_64",
            Architecture.Arm64 => "aarch64",
            _ => RuntimeInformation.OSArchitecture.ToString().ToLowerInvariant(),
        };
        return os + "-" + arch;
    }

    /// <summary>
    /// The platform the expr-bits.txt already on disk records on its second
    /// line, or null when the file is missing or carries no platform line.
    /// </summary>
    private static string RecordedPlatform(string path)
    {
        try
        {
            using var reader = new StreamReader(path);
            string pin = reader.ReadLine();
            string platform = reader.ReadLine();
            if (pin != null && pin.StartsWith("pin ") && platform != null && platform.StartsWith("platform "))
            {
                return platform.Substring("platform ".Length);
            }
        }
        catch (IOException)
        {
        }
        catch (UnauthorizedAccessException)
        {
        }
        return null;
    }

    private static string RunExprBits(string revision)
    {
        var api = (Phlox.ScriptEngine.ILSLSystemAPI)RuntimeHelpers.GetUninitializedObject(
            typeof(Phlox.ScriptEngine.LSLSystemAPI));
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "platform " + HostPlatform());
        foreach (var (name, call) in ExprBitCases)
        {
            Line(sb, name + " " + BitConverter.SingleToUInt32Bits(call(api)).ToString("x8"));
        }
        return sb.ToString();
    }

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
    // stays inside float32, so the pin's compiler accepts it; TB253 blocks
    // only literals that saturate to an infinity.
    //
    // The first zero literal in the script is the <0, 0, 0, 0> of the first
    // case, so the pin's constant-pool dedup (TB255) gives every zero in the
    // script the +0 sign the one-case replay scripts have.
    private static readonly (string Name, string Expr)[] RotCases =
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
    private static string RotScript()
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in RotCases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + (string)(").Append(expr).Append("));\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>rot-cases.txt: the case name and expression of every said line, tab separated.</summary>
    private static string RotCasesText()
    {
        var sb = new StringBuilder();
        foreach (var (name, expr) in RotCases)
        {
            sb.Append(name).Append('\t').Append(expr).Append('\n');
        }
        return sb.ToString();
    }

    // The twenty-four rotation cases as the float32 bits the pinned Phlox
    // methods return, one recording per arithmetic path (rot-bits-sse41.txt
    // and rot-bits-scalar.txt), as expr-bits.txt does for the math family.
    // The calls are direct and the instance uninitialized: the bodies at
    // LSLSystemAPI.cs 1389-1478 build their values from the static Vector3
    // and Quaternion operators and from Math/MathF and touch no instance
    // state. The path a recording carries is the host's Sse41.IsSupported
    // answer, which RunRotBits writes into the file's second line.
    //
    // The five-digit said text cannot see any of this. A one-ulp difference in
    // the quaternion square sum, in a normalize that multiplies a reciprocal
    // instead of dividing, or in the sign of a zero component leaves every
    // said line unchanged, so the bits are the only recording that makes the
    // port's normalize decisions checkable on both paths (docs/found/
    // Q338.md). The three llRot2Euler cases whose X angle is -0 also pin
    // that sign: the summed text form turns -0 into +0 and cannot show it.
    //
    // Two cases the review names are here. rot2fwd_pathsplit is the input
    // whose five-digit text the two branches spell differently
    // (<-0.80934, 0.04679, 0.58548> on the SSE4.1 path and
    // <-0.80934, 0.04679, 0.58547> on the scalar one), so it stays out of
    // rot.txt, whose text must be path-independent, and is in both bits
    // files. rotbetween_inf_cross
    // is the pair whose cross product overflows to <inf, 0, 0>: the
    // normalize guard passes on the infinite length squared and answers
    // <NaN, 0, 0>, so the NaN-axis branch of llRotBetween (LSLSystemAPI.cs
    // 1470) answers Identity on both paths.
    //
    // No case answers a NaN. .NET's Atan2 and Acos carry the opposite NaN
    // payload sign from glibc's on those inputs (docs/found/Q338.md), both
    // render as "NaN" in every text form either engine has, and a payload bit
    // is therefore not a difference either engine can show; the NaN case stays
    // in rot.txt, where the text is the observable.
    private static float[] Xyz(Vector3 v) => new[] { v.X, v.Y, v.Z };

    private static float[] Xyzw(Quaternion q) => new[] { q.X, q.Y, q.Z, q.W };

    private const float Sqrt2Half = 0.7071067811865476f;
    private const float PiHalf = 1.5707963267948966f;

    private static readonly (string Name, Func<Phlox.ScriptEngine.ILSLSystemAPI, float[]> Call)[]
        RotBitCases =
    {
        // The three -0 X angles the summed text hides, and the two other
        // llRot2Euler paths: the zero quaternion that runs the full path, and
        // the m == 0 rotation that answers Vector3.Zero.
        ("rot2euler_zero_quat", api => Xyz(api.llRot2Euler(new Quaternion(0f, 0f, 0f, 0f)))),
        ("rot2euler_identity", api => Xyz(api.llRot2Euler(new Quaternion(0f, 0f, 0f, 1f)))),
        ("rot2euler_z90", api => Xyz(api.llRot2Euler(new Quaternion(0f, 0f, Sqrt2Half, Sqrt2Half)))),
        ("rot2euler_180diag", api => Xyz(api.llRot2Euler(new Quaternion(Sqrt2Half, Sqrt2Half, 0f, 0f)))),
        ("rot2euler_m0", api => Xyz(api.llRot2Euler(new Quaternion(0.5f, 0.5f, 0f, 0f)))),
        ("rot2euler_x90", api => Xyz(api.llRot2Euler(api.llEuler2Rot(new Vector3(PiHalf, 0f, 0f))))),
        // The pitch-sine pole: a 90-degree turn about Y maps <0, 0, 1> onto
        // <1, 0, 0>, so the sine reaches 1 and the clamp to x = 0 runs.
        // Without this case the clamp is dead in every recording.
        ("rot2euler_ypole", api => Xyz(api.llRot2Euler(new Quaternion(0f, Sqrt2Half, 0f, Sqrt2Half)))),
        // The vector normalize: an input quaternion of no unit length, so the
        // length guard, the divide and the left-to-right square sum all run.
        ("rot2fwd_scaled", api => Xyz(api.llRot2Fwd(new Quaternion(0.3f, -0.4f, 0.15f, 0.86f)))),
        // The review's input: the two branches' five-digit texts differ here,
        // so both bits files carry it.
        ("rot2fwd_pathsplit", api => Xyz(api.llRot2Fwd(new Quaternion(0.1f, -0.87f, 0.38f, 0.29f)))),
        ("rot2left_z90", api => Xyz(api.llRot2Left(new Quaternion(0f, 0f, Sqrt2Half, Sqrt2Half)))),
        ("rot2up_identity", api => Xyz(api.llRot2Up(new Quaternion(0f, 0f, 0f, 1f)))),
        // llRotBetween: the magnitude product of two lengths, the clamp and
        // the axis normalize, plus the two early answers.
        ("rotbetween_zero_pair", api => Xyzw(api.llRotBetween(Vector3.Zero, Vector3.Zero))),
        ("rotbetween_parallel", api => Xyzw(api.llRotBetween(new Vector3(1f, 0f, 0f), new Vector3(2f, 0f, 0f)))),
        ("rotbetween_generic", api => Xyzw(api.llRotBetween(new Vector3(1f, 2f, 3f), new Vector3(-0.5f, 0.25f, 2f)))),
        // The cross of <0, 1e30, 0> and <0, 0, 1e30> overflows to <inf, 0,
        // 0>: the guard passes on the infinite length squared, the normalize
        // answers <NaN, 0, 0>, and the NaN-axis branch answers Identity on
        // both paths.
        ("rotbetween_inf_cross", api => Xyzw(api.llRotBetween(new Vector3(0f, 1e30f, 0f), new Vector3(0f, 0f, 1e30f)))),
        // llEuler2Rot ends in Quaternion.Normalize, the one pairwise square
        // sum of the four, on a rotation of no unit length.
        ("euler2rot_z90", api => Xyzw(api.llEuler2Rot(new Vector3(0f, 0f, PiHalf)))),
        ("euler2rot_generic", api => Xyzw(api.llEuler2Rot(new Vector3(0.3f, -1.1f, 2.2f)))),
        // The last four are the two normalizes' orders and their divide, each
        // on an input the search found where the other choice moves a result
        // bit. The first two pair: Quaternion.Normalize's (x²+y²)+(z²+w²)
        // against ((x²+y²)+z²)+w², and its divide against a reciprocal
        // multiply. The last two do the same for Vector3.Normalize's
        // left-to-right sum over the zero fourth lane. Without these the two
        // orders and the two forms agree on every other case here, and a
        // reverted port would still match the recording.
        ("euler2rot_pairwise", api => Xyzw(api.llEuler2Rot(new Vector3(0.12621915340423584f, 0.9259252548217773f, -0.0014971954515203834f)))),
        ("euler2rot_reciprocal", api => Xyzw(api.llEuler2Rot(new Vector3(1.0158886909484863f, 0.7627138495445251f, -2.2605390548706055f)))),
        // llAxes2Rot's three branches and its 0.5f / sqrt form.
        ("axes2rot_scaled", api => Xyzw(api.llAxes2Rot(new Vector3(2f, 0f, 0f), new Vector3(0f, 1f, 0f), new Vector3(0f, 0f, 1f)))),
        ("axes2rot_xbranch", api => Xyzw(api.llAxes2Rot(new Vector3(0.9f, 0f, 0f), new Vector3(0f, -0.5f, 0f), new Vector3(0f, 0f, -0.5f)))),
        // CreateFromAxisAngle through the instance Normalize, and its zero
        // axis, which takes the guard and answers the zero vector.
        ("axisangle_z90", api => Xyzw(api.llAxisAngle2Rot(new Vector3(0f, 0f, 1f), PiHalf))),
        ("axisangle_zero_axis", api => Xyzw(api.llAxisAngle2Rot(Vector3.Zero, PiHalf))),
        ("axisangle_pairwise", api => Xyzw(api.llAxisAngle2Rot(new Vector3(0.8102707266807556f, -1.0263676643371582f, -0.3743351697921753f), PiHalf))),
        ("axisangle_reciprocal", api => Xyzw(api.llAxisAngle2Rot(new Vector3(-3.664957284927368f, 3.8575472831726074f, 3.718062162399292f), PiHalf))),
    };

    /// <summary>
    /// The arithmetic path this host records: the pin's OpenMetaverse types
    /// branch on Sse41.IsSupported, and the recorded bits are of the branch
    /// it answers.
    /// </summary>
    private static string RotArithmetic() => Sse41.IsSupported ? "sse41" : "scalar";

    /// <summary>
    /// rot-bits-<path>.txt: the pin, the arithmetic path and one case name
    /// with the lowercase hex float32 bits of every component, in list order.
    /// No scene is started.
    /// </summary>
    private static string RunRotBits(string revision)
    {
        var api = (Phlox.ScriptEngine.ILSLSystemAPI)RuntimeHelpers.GetUninitializedObject(
            typeof(Phlox.ScriptEngine.LSLSystemAPI));
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "arithmetic " + RotArithmetic());
        foreach (var (name, call) in RotBitCases)
        {
            var words = call(api).Select(bit => BitConverter.SingleToUInt32Bits(bit).ToString("x8"));
            Line(sb, name + " " + string.Join(' ', words));
        }
        return sb.ToString();
    }

    /// <summary>
    /// The pin and the arithmetic path the bits file at <paramref name="path"/>
    /// records on its first two lines, or null when the file is missing or its
    /// lines are not the bits header.
    /// </summary>
    private static (string Pin, string Arithmetic)? RecordedBitsHeader(string path)
    {
        try
        {
            using var reader = new StreamReader(path);
            string pin = reader.ReadLine();
            string arithmetic = reader.ReadLine();
            if (pin != null && pin.StartsWith("pin ") && arithmetic != null && arithmetic.StartsWith("arithmetic "))
            {
                return (pin.Substring("pin ".Length), arithmetic.Substring("arithmetic ".Length));
            }
        }
        catch (IOException)
        {
        }
        catch (UnauthorizedAccessException)
        {
        }
        return null;
    }

    private static readonly TimeSpan Cap = TimeSpan.FromSeconds(120);

    private static int Main(string[] args)
    {
        bool yengine = args.Contains("--yengine");
        bool bitsOnly = args.Contains("--bits-only");
        string[] rest = args.Where(a => a != "--yengine" && a != "--bits-only").ToArray();
        if (rest.Length != 4 || (rest[0] != "generate" && rest[0] != "verify") || rest[2] != "--revision")
        {
            Console.Error.WriteLine("usage: ScriptOracle generate|verify <directory> --revision <sha> [--yengine] [--bits-only]");
            return 2;
        }
        string action = rest[0];
        string directory = Path.GetFullPath(rest[1]);
        string revision = rest[3];
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        // SceneHelpers loads the simulator service assemblies relative to the working directory.
        Directory.SetCurrentDirectory(AppContext.BaseDirectory);

        // The rotation bits the host's Sse41.IsSupported answer records; the
        // other path's file is kept, as expr-bits.txt is on another platform.
        string rotArithmetic = RotArithmetic();
        string hostBitsFile = "rot-bits-" + rotArithmetic + ".txt";
        string otherBitsFile = "rot-bits-" + (rotArithmetic == "sse41" ? "scalar" : "sse41") + ".txt";
        string otherArithmetic = rotArithmetic == "sse41" ? "scalar" : "sse41";

        string defaults = null;
        string flood = null;
        string expr = null;
        string reset = null;
        string rot = null;
        string exprBits = null;
        string rotBits;
        try
        {
            rotBits = RunRotBits(revision);
            if (!bitsOnly)
            {
                defaults = RunDefault(revision, yengine);
                flood = RunFlood(revision, yengine);
                expr = RunExpr(revision, yengine);
                reset = RunReset(revision, yengine);
                rot = RunRot(revision, yengine);
                exprBits = RunExprBits(revision);
            }
        }
        catch (Exception e)
        {
            Console.Error.WriteLine("script oracle: " + e);
            return 1;
        }

        var utf8 = new UTF8Encoding(encoderShouldEmitUTF8Identifier: false);
        var files = new List<(string Name, byte[] Bytes)>();
        string digest = null;
        if (!bitsOnly)
        {
            byte[] defaultBytes = utf8.GetBytes(defaults);
            byte[] floodBytes = utf8.GetBytes(flood);
            byte[] exprBytes = utf8.GetBytes(expr);
            byte[] resetBytes = utf8.GetBytes(reset);
            byte[] rotBytes = utf8.GetBytes(rot);
            digest = Hex(SHA256.HashData(defaultBytes.Concat(floodBytes).Concat(exprBytes).Concat(resetBytes).Concat(rotBytes).ToArray())) + "\n";
            files.AddRange(new (string Name, byte[] Bytes)[]
            {
                ("default.txt", defaultBytes),
                ("flood.txt", floodBytes),
                ("flood.lsl", utf8.GetBytes(FloodScript)),
                ("expr.txt", exprBytes),
                ("expr.lsl", utf8.GetBytes(ExprScript())),
                ("expr-cases.txt", utf8.GetBytes(ExprCasesText())),
                ("reset.txt", resetBytes),
                ("reset.lsl", utf8.GetBytes(ResetLsl())),
                ("expr-bits.txt", utf8.GetBytes(exprBits)),
                ("rot.txt", rotBytes),
                ("rot.lsl", utf8.GetBytes(RotScript())),
                ("rot-cases.txt", utf8.GetBytes(RotCasesText())),
            });
        }
        files.Add((hostBitsFile, utf8.GetBytes(rotBits)));
        if (!bitsOnly)
        {
            files.Add(("digest.txt", utf8.GetBytes(digest)));
        }

        if (action == "generate")
        {
            Directory.CreateDirectory(directory);
            foreach (var (name, bytes) in files)
            {
                if (name == "expr-bits.txt")
                {
                    string recorded = RecordedPlatform(Path.Combine(directory, name));
                    if (recorded != null && recorded != HostPlatform())
                    {
                        Console.WriteLine($"script oracle: expr-bits.txt was recorded on {recorded}; this host is {HostPlatform()} — keeping the committed file");
                        continue;
                    }
                }
                File.WriteAllBytes(Path.Combine(directory, name), bytes);
            }
            var header = RecordedBitsHeader(Path.Combine(directory, otherBitsFile));
            if (header == null)
            {
                Console.WriteLine($"script oracle: {otherBitsFile} is missing; regenerate it on a host that answers the {otherArithmetic} path (the QEMU run in docs/found/Q338.md)");
            }
            else if (header.Value.Arithmetic == rotArithmetic)
            {
                Console.WriteLine($"script oracle: {otherBitsFile} is mislabeled: it records the {header.Value.Arithmetic} path — leaving it for a human");
            }
            else
            {
                Console.WriteLine($"script oracle: keeping the committed {otherBitsFile} recorded on the {header.Value.Arithmetic} path");
            }
            if (bitsOnly)
            {
                Console.WriteLine($"script oracle: wrote {directory} ({hostBitsFile}, {rotArithmetic} path)");
            }
            else
            {
                Console.WriteLine($"script oracle: wrote {directory} ({digest.Trim()})");
            }
            return 0;
        }
        int failures = 0;
        foreach (var (name, bytes) in files)
        {
            string path = Path.Combine(directory, name);
            if (name == "expr-bits.txt")
            {
                string recorded = RecordedPlatform(path);
                if (recorded != null && recorded != HostPlatform())
                {
                    Console.WriteLine($"script oracle: expr-bits.txt was recorded on {recorded}; this host is {HostPlatform()} — skipping the bits comparison");
                    continue;
                }
            }
            if (!SameBytes(path, bytes))
            {
                Console.Error.WriteLine($"script oracle: {name} differs from this run");
                failures++;
            }
        }
        // The other path's recording: this host cannot take it, so verify its
        // header and skip its bytes, as it does for expr-bits.txt on another
        // platform.
        var other = RecordedBitsHeader(Path.Combine(directory, otherBitsFile));
        if (other == null)
        {
            Console.Error.WriteLine($"script oracle: {otherBitsFile} is missing or carries no bits header");
            failures++;
        }
        else if (other.Value.Pin != revision || other.Value.Arithmetic != otherArithmetic)
        {
            Console.Error.WriteLine($"script oracle: {otherBitsFile} records {other.Value.Pin} on the {other.Value.Arithmetic} path; expected {revision} on the {otherArithmetic} path");
            failures++;
        }
        else
        {
            Console.WriteLine($"script oracle: {otherBitsFile} records the {otherArithmetic} path at the pin; this host answers {rotArithmetic} — skipping its bytes comparison");
        }
        if (failures != 0) return 1;
        if (bitsOnly)
        {
            Console.WriteLine($"script oracle: {directory} matches ({hostBitsFile}, {rotArithmetic} path)");
        }
        else
        {
            Console.WriteLine($"script oracle: {directory} matches ({digest.Trim()})");
        }
        return 0;
    }

    /// <summary>
    /// Whether the file at <paramref name="path"/> holds exactly <paramref name="want"/>. It reads at most one byte
    /// more than <paramref name="want"/>, so an oversized file is a mismatch and is never read whole.
    /// </summary>
    private static bool SameBytes(string path, byte[] want)
    {
        try
        {
            using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            byte[] got = new byte[want.Length + 1];
            int filled = 0;
            while (filled < got.Length)
            {
                int n = file.Read(got, filled, got.Length - filled);
                if (n == 0) break;
                filled += n;
            }
            return filled == want.Length && got.AsSpan(0, filled).SequenceEqual(want);
        }
        catch (IOException)
        {
            return false;
        }
        catch (UnauthorizedAccessException)
        {
            return false;
        }
    }

    // ── The default script ────────────────────────────────────────────────────

    private static string RunDefault(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        var near = Viewer(h, NearId, NearAt);
        var far = Viewer(h, FarId, FarAt);
        var nearChat = new List<ChatCall>();
        var farChat = new List<ChatCall>();
        near.OnReceivedChatMessage += (m, t, p, n, f, o, s, a) => { lock (nearChat) nearChat.Add(new ChatCall(m, t, p, n, f, o, s, a)); };
        far.OnReceivedChatMessage += (m, t, p, n, f, o, s, a) => { lock (farChat) farChat.Add(new ChatCall(m, t, p, n, f, o, s, a)); };

        string source = Constants.DefaultScriptText;
        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY) && h.Said.Count > 0, Cap))
            throw new InvalidOperationException("the default script did not finish state_entry: " + h.Diagnose(item));
        // A fixed window after it, so an event or a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the default script is " + h.RunStateOf(item));

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        Line(sb, "prim " + PrimName + " " + Source + " owner " + Owner + " at " + V(PrimAt));
        Line(sb, "viewer near " + NearId + " at " + V(NearAt));
        Line(sb, "viewer far " + FarId + " at " + V(FarAt));
        foreach (string e in tap.Log) Line(sb, "event " + e);
        foreach (var (channel, message) in h.SaidOn) Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        ChatCall[] nearCalls;
        ChatCall[] farCalls;
        lock (nearChat) nearCalls = nearChat.ToArray();
        lock (farChat) farCalls = farChat.ToArray();
        foreach (ChatCall c in nearCalls) Line(sb, "chat near " + c.Fields());
        foreach (ChatCall c in farCalls) Line(sb, "chat far " + c.Fields());
        // TestClient takes SendChatMessage's arguments before any bytes are made. Each call is handed to the pin's
        // own LLClientView.SendChatMessage on a fresh circuit, and the datagram it puts on the socket is recorded.
        foreach (ChatCall c in nearCalls) Line(sb, "packet near " + Hex(c.Datagram()));
        foreach (ChatCall c in farCalls) Line(sb, "packet far " + Hex(c.Datagram()));
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    private static TestClient Viewer(SchedulerHarness h, UUID id, Vector3 at)
    {
        var sp = SceneHelpers.AddScenePresence(h.Scene, id);
        sp.AbsolutePosition = at;
        if (Vector3.Distance(sp.AbsolutePosition, at) > 0.01f)
            throw new InvalidOperationException("viewer " + id + " is at " + sp.AbsolutePosition + ", not " + at);
        return (TestClient)sp.ControllingClient;
    }

    /// <summary>One SendChatMessage call a viewer's TestClient received, with the arguments as passed.</summary>
    private sealed record ChatCall(
        string Message, byte Type, Vector3 From, string Name, UUID Source, UUID Owner, byte SourceType, byte Audible)
    {
        public string Fields()
            => "type " + Type + " source " + SourceType + " audible " + Audible
               + " from " + Source + " owner " + Owner + " at " + V(From)
               + " name " + Hex(Encoding.UTF8.GetBytes(Name ?? string.Empty))
               + " message " + Hex(Encoding.UTF8.GetBytes(Message ?? string.Empty));

        /// <summary>
        /// The datagram the pin's LLClientView.SendChatMessage sends for this call: the first reliable packet of a
        /// fresh LLUDPClient, sent through LLUDPServer to a loopback socket and read back from it.
        /// </summary>
        public byte[] Datagram()
        {
            using var listener = new UdpClient(new IPEndPoint(IPAddress.Loopback, 0));
            var remote = (IPEndPoint)listener.Client.LocalEndPoint!;
            using var serverSocket = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            serverSocket.Bind(new IPEndPoint(IPAddress.Loopback, 0));
            var server = (LLUDPServer)RuntimeHelpers.GetUninitializedObject(typeof(LLUDPServer));
            SetMember(server, "m_udpSocket", serverSocket);
            var rates = new ThrottleRates(new IniConfigSource(new StringReader("")));
            var parent = new TokenBucket(null, rates.Total, rates.Total);
            var client = new LLUDPClient(server, rates, parent, 1, UUID.Zero, remote, 0, 0);
            if (!client.IsConnected)
                throw new InvalidOperationException("the capture circuit is not connected");
            var view = (LLClientView)RuntimeHelpers.GetUninitializedObject(typeof(LLClientView));
            SetMember(view, "m_udpServer", server);
            SetMember(view, "m_udpClient", client);
            view.SendChatMessage(Message, Type, From, Name, Source, Owner, SourceType, Audible);
            listener.Client.ReceiveTimeout = 2000;
            IPEndPoint from = new(IPAddress.Any, 0);
            byte[] got = listener.Receive(ref from);
            if (got.Length < 10 || got[0] != 0x40 || got[1] != 0 || got[2] != 0 || got[3] != 0 || got[4] != 1
                || got[6] != 0xff || got[7] != 0xff || got[8] != 0 || got[9] != 139)
                throw new InvalidOperationException(
                    "the chat datagram is not the first reliable ChatFromSimulator "
                    + Convert.ToHexString(got.AsSpan(0, Math.Min(10, got.Length))));
            if (client.CurrentSequence != 1)
                throw new InvalidOperationException("the capture circuit is at sequence " + client.CurrentSequence);
            listener.Client.ReceiveTimeout = 200;
            try
            {
                listener.Receive(ref from);
                throw new InvalidOperationException("SendChatMessage sent more than one datagram");
            }
            catch (SocketException e) when (e.SocketErrorCode == SocketError.TimedOut)
            {
            }
            return got;
        }
    }

    private static void SetMember(object target, string name, object value)
    {
        for (Type cursor = target.GetType(); cursor != null; cursor = cursor.BaseType)
        {
            FieldInfo field = cursor.GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (field != null)
            {
                field.SetValue(target, value);
                return;
            }
        }
        throw new InvalidOperationException(name + " was not found");
    }

    // ── The flood ─────────────────────────────────────────────────────────────

    private static string RunFlood(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(withYEngine: yengine);
        RequireEngines(h, yengine);
        UUID item = h.RezScript(FloodScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the flood script did not reach llSleep: " + h.Diagnose(item));
        if (tap.Queue().Count != 0)
            throw new InvalidOperationException("the flood script's queue is not empty before the flood");

        var exe = h.Engine.GetType().GetField("m_ExeScheduler", BindingFlags.NonPublic | BindingFlags.Instance)!.GetValue(h.Engine)!;
        var post = exe.GetType().GetMethod("PostEvent")!;
        var posts = new List<(SupportedEventList.Events Type, PostedEvent Evt, Ref<bool> Completed)>();
        foreach (var (type, count) in FloodPosts)
        {
            for (int i = 0; i < count; i++)
            {
                var done = new Ref<bool>();
                var evt = new PostedEvent
                {
                    EventType = type,
                    Args = type switch
                    {
                        SupportedEventList.Events.TOUCH_START => new object[] { 1 },
                        SupportedEventList.Events.ON_REZ => new object[] { 0 },
                        _ => Array.Empty<object>(),
                    },
                    Completed = () => done.Value = true,
                };
                posts.Add((type, evt, done));
                post.Invoke(exe, new object[] { item, evt });
            }
        }
        // One pass of the execution scheduler takes the posts in; the script sleeps through it.
        tap.ExePass();
        if (h.RunStateOf(item) != "Sleeping")
            throw new InvalidOperationException("the flood script woke: " + h.RunStateOf(item));
        var exePending = exe.GetType().GetProperty("PendingEventCount", BindingFlags.NonPublic | BindingFlags.Instance)!;
        if ((int)exePending.GetValue(exe)! != 0)
            throw new InvalidOperationException("posts are still pending after the pass");

        List<PostedEvent> queue = tap.Queue();
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(FloodScript))));
        Line(sb, "busy " + h.RunStateOf(item));
        int dropped = 0;
        for (int i = 0; i < posts.Count; i++)
        {
            var (type, evt, completed) = posts[i];
            bool queued = queue.Any(q => ReferenceEquals(q, evt));
            if (queued == completed.Value)
                throw new InvalidOperationException($"post {i + 1} is {(queued ? "queued and completed" : "neither queued nor completed")}");
            if (!queued) dropped++;
            Line(sb, $"post {i + 1} {type} {(queued ? "queued" : "dropped")}");
        }
        Line(sb, "posted " + posts.Count);
        Line(sb, "dropped " + dropped);
        Line(sb, "queued " + queue.Count);
        foreach (var evt in queue)
        {
            int index = posts.FindIndex(p => ReferenceEquals(p.Evt, evt));
            if (index < 0) throw new InvalidOperationException("the queue holds an event the flood did not post: " + evt.EventType);
            Line(sb, $"queue {index + 1} {evt.EventType}");
        }
        return sb.ToString();
    }

    // ── Reset and state change (P4.19g) ───────────────────────────────────────

    /// <summary>One section of the reset run: the engine it ran on and its recorded lines.</summary>
    private sealed record Section(string Engine, string Body);

    /// <summary>
    /// P4.19g's recording. The engine clock is the pin's test seam (Clock.SetSourceForTesting), frozen and
    /// moved by hand, so a sleep, a timer wake and the reset throttle's one-second period are exact and the
    /// run is reproducible. Each section is its own harness, as the default and flood runs are, and the
    /// chat throttle is off so that only the reset throttle can put a script to sleep. Every section asserts
    /// the behavior the row names before it records what the engine did.
    /// </summary>
    private static string RunReset(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            Section[] sections =
            {
                RunStateChange(yengine, ref now),
                RunTimer(yengine, ref now),
                RunGlobalsReset(yengine, ref now),
                RunResetStorm(yengine, ref now),
            };
            string engine = sections[0].Engine;
            foreach (Section section in sections)
                Require(section.Engine == engine, "the reset sections ran on different engines");
            Require(engine == "InWorldz.Phlox", "the reset run engine is " + engine);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + engine);
            foreach (var (name, source) in ResetScripts)
                Line(sb, "script " + name + " " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
            foreach (Section section in sections) sb.Append(section.Body);
            return sb.ToString();
        }
        finally
        {
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>reset.lsl: the four scripts, each behind a "// == &lt;name> ==" marker line.</summary>
    private static string ResetLsl()
    {
        var sb = new StringBuilder();
        foreach (var (name, source) in ResetScripts)
        {
            Line(sb, "// == " + name + " ==");
            sb.Append(source);
        }
        return sb.ToString();
    }

    /// <summary>
    /// The state change (PhloxExecutionScheduler.OnStateChange): state_exit then state_entry, the event
    /// queue cleared with the touches waiting on it, and the listens released. Three touch_start posts
    /// queue while the script sleeps in state_entry; the first one to wake changes the state, and the
    /// other two are cleared with the queue instead of running.
    /// </summary>
    private static Section RunStateChange(bool yengine, ref ulong now)
    {
        using var h = ResetHarness(yengine);
        UUID item = h.RezScript(ResetScripts[0].Source);
        var tap = new EventTap(h, item);
        var exe = ExeScheduler(h);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the state-change script never slept: " + h.Diagnose(item));
        int armed = h.Engine.ListenManager.ListenCount;
        Require(armed == 1, "the state-change script has " + armed + " listens after state_entry");
        for (int i = 0; i < 3; i++)
            exe.PostEvent(item, new PostedEvent
            {
                EventType = SupportedEventList.Events.TOUCH_START,
                Args = new object[] { 1 },
            });
        if (!tap.PumpUntil(() => tap.Queue().Count == 3, Cap))
            throw new InvalidOperationException("the three touches never queued: " + h.Diagnose(item));

        now += 30_000;   // the llSleep(30.0) wake
        if (!tap.PumpUntil(() => CountSaid(h, "quiet") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the state change never finished: " + h.Diagnose(item));

        Require(h.Engine.ListenManager.ListenCount == 0, "listens survived the state change");
        Require(tap.Queue().Count == 0, "the event queue survived the state change");
        string[] said = ScriptLines(h);
        Require(said.SequenceEqual(new[] { "entry", "touched", "exit", "quiet" }),
            "the state change said [" + string.Join(",", said) + "]");
        string[] log = tap.Log.ToArray();
        Require(log[0] == "STATE_ENTRY ran", "the first event was not state_entry: " + string.Join(",", log));
        int exit = Array.FindIndex(log, e => e == "STATE_EXIT ran");
        int entry = Array.FindLastIndex(log, e => e == "STATE_ENTRY ran");
        Require(exit >= 0 && entry > exit, "state_exit did not run before state_entry: " + string.Join(",", log));
        Require(log.Count(e => e == "TOUCH_START dropped") == 2 && log.Count(e => e == "TOUCH_START ran") == 1,
            "the cleared touches are not two dropped and one ran: " + string.Join(",", log));

        var sb = new StringBuilder();
        Line(sb, "section state-change");
        Line(sb, "listens armed " + armed);
        Line(sb, "queued 3");
        for (int i = 1; i <= 3; i++) Line(sb, "queue " + i + " TOUCH_START");
        foreach (string e in log) Line(sb, "event " + e);
        foreach (string s in said) Line(sb, "said " + s);
        Line(sb, "listens after 0");
        Line(sb, "queue after 0");
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The timer across a state change (PhloxExecutionScheduler.FindEventHandler and CheckAndResetTimer):
    /// an armed timer carries into a new state that has timer() and is not re-armed into one that has
    /// none. The engine clock is moved by hand, so one 250 ms step is exactly one 0.2 s tick. Each tick's
    /// handler is captured as it runs, inside the pass that woke it, and its place in the event trace on
    /// each side of the two state changes is required before the section is recorded.
    /// </summary>
    private static Section RunTimer(bool yengine, ref ulong now)
    {
        using var h = ResetHarness(yengine);
        UUID item = h.RezScript(ResetScripts[1].Source);
        var tap = new EventTap(h, item);
        var exe = ExeScheduler(h);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the timer script never started: " + h.Diagnose(item));
        int armed = TimerHandles(exe);
        Require(armed == 1, "the armed timer has " + armed + " handles");

        now += 250;
        if (!tap.PumpUntil(() => CountSaid(h, "tick") >= 1, Cap))
            throw new InvalidOperationException("the armed timer never ticked: " + h.Diagnose(item));
        Require(CountSaid(h, "tick") == 1, "one 250 ms step ticked " + CountSaid(h, "tick") + " times");

        Drive(h, "d:keep");
        if (!tap.PumpUntil(() => CountSaid(h, "withtimer") == 1, Cap))
            throw new InvalidOperationException("the state with timer() never ran: " + h.Diagnose(item));
        int kept = TimerHandles(exe);
        Require(kept == 1, "the timer was not re-armed into the state that has timer(): " + kept + " handles");
        now += 250;
        if (!tap.PumpUntil(() => CountSaid(h, "tick") >= 2, Cap))
            throw new InvalidOperationException("the carried timer never ticked in the state that has timer()");
        Require(CountSaid(h, "tick") == 2, "the carried timer ticked " + CountSaid(h, "tick") + " times in one step");

        Drive(h, "d:drop");
        if (!tap.PumpUntil(() => CountSaid(h, "notimer") == 1, Cap))
            throw new InvalidOperationException("the state without timer() never ran: " + h.Diagnose(item));
        int dropped = TimerHandles(exe);
        Require(dropped == 0, "the timer survived into the state without timer(): " + dropped + " handles");
        now += 1000;
        tap.PumpFor(TimeSpan.FromMilliseconds(300));
        Require(CountSaid(h, "tick") == 2, "the dropped timer ticked " + CountSaid(h, "tick") + " times in total");

        // The event trace carries each timer handler where it ran: the first tick before
        // the listen that changes to the state that keeps it, and the carried tick
        // between that state's state_entry and the listen that changes to the state
        // that drops it. A timer wake posts its event inside a DoWork pass and the
        // same pass delivers it (CheckSleepingScripts, ProcessEventQueue), so the tap
        // wraps the handler's Completed as it is posted (EventTap's post hook); the
        // position below is the completion order the scheduler really ran.
        string[] log = tap.Log.ToArray();
        var tickAt = new List<int>();
        for (int i = 0; i < log.Length; i++)
            if (log[i] == "TIMER ran") tickAt.Add(i);
        Require(tickAt.Count == 2 && !log.Contains("TIMER dropped"),
            "the timer trace is not two ran timer handlers: " + string.Join(",", log));
        int keepListen = Array.FindIndex(log, e => e == "LISTEN ran");
        Require(keepListen >= 0 && tickAt[0] < keepListen,
            "the first tick did not run before the state change that keeps the timer: " + string.Join(",", log));
        int withEntry = -1;
        for (int i = tickAt[0] + 1; i < log.Length; i++)
            if (log[i] == "STATE_ENTRY ran") { withEntry = i; break; }
        int dropListen = -1;
        for (int i = withEntry + 1; i < log.Length; i++)
            if (log[i] == "LISTEN ran") { dropListen = i; break; }
        Require(withEntry >= 0 && dropListen >= 0 && tickAt[1] > withEntry && tickAt[1] < dropListen,
            "the carried tick did not run between the state that has timer() and the next listen: "
            + string.Join(",", log));

        var sb = new StringBuilder();
        Line(sb, "section timer");
        Line(sb, "timers armed " + armed);
        Line(sb, "ticks after arm 1");
        Line(sb, "timers kept " + kept);
        Line(sb, "ticks after keep 2");
        Line(sb, "timers dropped " + dropped);
        Line(sb, "ticks after drop 2");
        foreach (string e in tap.Log) Line(sb, "event " + e);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The reset (LSLSystemAPI.OnScriptReset and PhloxExecutionScheduler.ResetNow): a global does not
    /// survive llResetScript, and the events waiting on the queue are cleared with it. The script sleeps
    /// in a handler, two touches queue behind the sleep, and the handler's llResetScript clears them and
    /// starts the state again with the global back at its default.
    /// </summary>
    private static Section RunGlobalsReset(bool yengine, ref ulong now)
    {
        using var h = ResetHarness(yengine);
        UUID item = h.RezScript(ResetScripts[2].Source);
        var tap = new EventTap(h, item);
        var exe = ExeScheduler(h);
        if (!tap.PumpUntil(() => CountSaid(h, "entry g 0") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the globals script never started: " + h.Diagnose(item));

        Drive(h, "d:set");
        if (!tap.PumpUntil(() => CountSaid(h, "set 42") == 1, Cap))
            throw new InvalidOperationException("the global was never set: " + h.Diagnose(item));

        Drive(h, "d:go");
        if (!tap.PumpUntil(() => CountSaid(h, "busy") == 1 && h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the busy handler never slept: " + h.Diagnose(item));
        var signalled = new bool[2];
        for (int i = 0; i < 2; i++)
        {
            int slot = i;
            exe.PostEvent(item, new PostedEvent
            {
                EventType = SupportedEventList.Events.TOUCH_START,
                Args = new object[] { 1 },
                Completed = () => Volatile.Write(ref signalled[slot], true),
            });
        }
        if (!tap.PumpUntil(() => tap.Queue().Count == 2, Cap))
            throw new InvalidOperationException("the two touches never queued: " + h.Diagnose(item));

        now += 1000;   // the llSleep(1.0) wake, into the llResetScript
        if (!tap.PumpUntil(() => CountSaid(h, "entry g 0") == 2
                && Volatile.Read(ref signalled[0]) && Volatile.Read(ref signalled[1]), Cap))
            throw new InvalidOperationException("the reset never finished: " + h.Diagnose(item));

        Require(CountSaid(h, "touched") == 0, "a queued touch ran after the reset");
        Require(ResetSleeps(h, item) == 0, "one reset was throttled");
        string[] said = ScriptLines(h);
        Require(said.SequenceEqual(new[] { "entry g 0", "set 42", "busy", "entry g 0" }),
            "the reset said [" + string.Join(",", said) + "]");

        var sb = new StringBuilder();
        Line(sb, "section globals-reset");
        Line(sb, "said entry g 0");
        Line(sb, "said set 42");
        Line(sb, "said busy");
        Line(sb, "queued 2");
        Line(sb, "queue 1 TOUCH_START");
        Line(sb, "queue 2 TOUCH_START");
        Line(sb, "cleared 2");
        Line(sb, "said entry g 0");
        Line(sb, "touched 0");
        Line(sb, "reset-sleeps 0");
        foreach (string e in tap.Log) Line(sb, "event " + e);
        return new Section(h.Engine.Name, sb.ToString());
    }

    /// <summary>
    /// The reset throttle (LSLSystemAPI.ThrottleScriptResets): more than 5 resets in one second of the
    /// engine clock and the sixth sleeps 5 s before its fresh state_entry, with one warning on the debug
    /// channel. The clock is frozen for the whole storm, so all six resets fall in one second, and is then
    /// moved by hand to show the sleep lasts the full 5 s.
    /// </summary>
    private static Section RunResetStorm(bool yengine, ref ulong now)
    {
        using var h = ResetHarness(yengine);
        UUID item = h.RezScript(ResetScripts[3].Source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 1 && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the storm script never started: " + h.Diagnose(item));
        Require(ResetSleeps(h, item) == 0, "the storm script slept before the storm");

        for (int i = 1; i <= 5; i++)
        {
            Drive(h, "d:reset");
            if (!tap.PumpUntil(() => CountSaid(h, "entry") == i + 1, Cap))
                throw new InvalidOperationException(
                    "reset " + i + " never ran a fresh state_entry: " + h.Diagnose(item));
        }

        Drive(h, "d:reset");   // the sixth in the same frozen second
        if (!tap.PumpUntil(() => ResetSleeps(h, item) > 0 || h.RunStateOf(item) == "Sleeping", Cap))
            throw new InvalidOperationException("the sixth reset was not throttled: " + h.Diagnose(item));
        var state = (RuntimeState)h.StateOf(item);
        ulong wake = state.NextWakeup - InWorldz.Phlox.Util.Clock.Now;
        Require(ResetSleeps(h, item) == 1, "reset sleeps: " + ResetSleeps(h, item));
        Require(wake == 5000, "the throttle wake is " + wake + " ms, not 5000");
        Require(h.RunStateOf(item) == "Sleeping", "the throttled script is " + h.RunStateOf(item));
        int warnings = h.SaidOn.Count(s => s.Channel == 0x7FFFFFFF && s.Message.Contains("too frequently"));
        Require(warnings == 1, "the storm warned " + warnings + " times, not once");
        int entries = CountSaid(h, "entry");
        Require(entries == 6, "the sixth reset ran state_entry before its sleep: " + entries + " entries");

        now += 4999;
        tap.PumpFor(TimeSpan.FromMilliseconds(300));
        Require(h.RunStateOf(item) == "Sleeping", "the script woke before the 5 s were up");
        Require(CountSaid(h, "entry") == 6, "state_entry ran before the 5 s were up");
        now += 1;
        if (!tap.PumpUntil(() => CountSaid(h, "entry") == 7, Cap))
            throw new InvalidOperationException("the script never woke from the throttle: " + h.Diagnose(item));

        var sb = new StringBuilder();
        Line(sb, "section reset-storm");
        Line(sb, "reset-sleeps before 0");
        Line(sb, "resets 6");
        Line(sb, "throttled-at 6");
        Line(sb, "reset-sleeps 1");
        Line(sb, "runstate Sleeping");
        Line(sb, "wake 5000");
        Line(sb, "warned " + (warnings == 1 ? "yes" : "no"));
        Line(sb, "warned-count " + warnings);
        Line(sb, "entries 6");
        Line(sb, "entries after wake 7");
        return new Section(h.Engine.Name, sb.ToString());
    }

    // ── The F1.1 math cases ───────────────────────────────────────────────────

    private static string RunExpr(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        string source = ExprScript();
        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= ExprCases.Length && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the expr script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the expr script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != ExprCases.Length)
            throw new InvalidOperationException($"the expr script said {h.SaidOn.Count} lines, not {ExprCases.Length}");

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel != 0)
                throw new InvalidOperationException("the expr script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    // ── The F1.4 rotation cases ──────────────────────────────────────────────

    private static string RunRot(string revision, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());

        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        string source = RotScript();
        UUID item = h.RezScriptInto(part, source);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= RotCases.Length && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the rot script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the rot script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != RotCases.Length)
            throw new InvalidOperationException($"the rot script said {h.SaidOn.Count} lines, not {RotCases.Length}");

        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(source))));
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel != 0)
                throw new InvalidOperationException("the rot script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    // ── Helpers ───────────────────────────────────────────────────────────────

    /// <summary>
    /// A harness for the reset run: the chat throttle off, so that only the reset throttle can put a
    /// script to sleep, and no per-script listen-event cap, so the few driving lines are never refused
    /// whatever the frozen clock does to a rate window.
    /// </summary>
    private static SchedulerHarness ResetHarness(bool yengine)
    {
        var h = new SchedulerHarness(
            cfg => cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false"), withYEngine: yengine);
        RequireEngines(h, yengine);
        h.Engine.ListenManager.MaxListenEventsPerSecond = 0;
        return h;
    }

    /// <summary>One line of chat on the driving channel, as a resident would say it.</summary>
    private static void Drive(SchedulerHarness h, string message)
        => h.Scene.SimChat(message, ChatTypeEnum.Region, 7, h.Prim.AbsolutePosition, "tester", UUID.Random(), false);

    /// <summary>The lines the script said on channel 0, in order. The driving lines are on channel 7.</summary>
    private static string[] ScriptLines(SchedulerHarness h)
        => h.SaidOn.Where(s => s.Channel == 0).Select(s => s.Message).ToArray();

    private static int CountSaid(SchedulerHarness h, string line)
        => h.SaidOn.Count(s => s.Channel == 0 && s.Message == line);

    private static PhloxExecutionScheduler ExeScheduler(SchedulerHarness h)
        => (PhloxExecutionScheduler)h.Engine.GetType()
            .GetField("m_ExeScheduler", BindingFlags.NonPublic | BindingFlags.Instance)!
            .GetValue(h.Engine)!;

    private static int TimerHandles(PhloxExecutionScheduler exe)
    {
        var handles = exe.GetType().GetField("m_TimerHandles", BindingFlags.NonPublic | BindingFlags.Instance)!
            .GetValue(exe);
        return ((System.Collections.ICollection)handles).Count;
    }

    private static int ResetSleeps(SchedulerHarness h, UUID item) => h.ApiFor(item).ResetSleepCount;

    private static void Require(bool ok, string problem)
    {
        if (!ok) throw new InvalidOperationException("script oracle reset run: " + problem);
    }

    private static void RequireEngines(SchedulerHarness h, bool yengine)
    {
        if (yengine != (h.YEngine != null))
            throw new InvalidOperationException("YEngine is " + (h.YEngine != null ? "up" : "not up") + " on the scene");
        if (yengine) Console.WriteLine("script oracle: YEngine is on the scene, registered before Phlox");
    }

    private static void Line(StringBuilder sb, string line) => sb.Append(line).Append('\n');

    private static string V(Vector3 v) => F(v.X) + " " + F(v.Y) + " " + F(v.Z);

    private static string F(float f) => f.ToString("R", CultureInfo.InvariantCulture);

    private static string Hex(byte[] bytes) => Convert.ToHexString(bytes).ToLowerInvariant();

    private sealed class Ref<T> { public T Value; }
}

/// <summary>
/// Pumps the harness's two schedulers by hand and sees every event posted to one script. After the loader's DoWork
/// (which posts a fresh script's state_entry, PhloxExecutionScheduler.FinishedLoading) and before the execution
/// scheduler's, the pending posts are read and each one's Completed is wrapped. The scheduler calls Completed once,
/// when the handler finished (the event is then the script's RunningEvent, TransitionToWait) or when the event was
/// dropped. After every pass the running event is checked against what was seen, so an event that bypassed the tap
/// stops the run.
/// <para>
/// Reading the pending list between passes is not enough on its own: a timer wake posts its event inside an
/// execution-scheduler pass (CheckSleepingScripts) and ProcessEventQueue delivers it in that same pass, so the
/// handler would run unseen. The tap therefore also wraps the scheduler's work-arrived callback, which PostEvent
/// calls once the post is in the pending list, and taps there too. An event is wrapped the moment it is posted,
/// whether the post came from between passes or from inside one; the passes themselves are untouched.
/// </para>
/// </summary>
internal sealed class EventTap
{
    private readonly SchedulerHarness m_h;
    private readonly UUID m_item;
    private readonly object m_loader;
    private readonly object m_exe;
    private readonly MethodInfo m_loaderWork;
    private readonly MethodInfo m_exeWork;
    private readonly FieldInfo m_pending;
    private readonly HashSet<PostedEvent> m_seen = new(ReferenceEqualityComparer.Instance);
    private readonly List<(SupportedEventList.Events Type, bool Ran)> m_done = new();

    public EventTap(SchedulerHarness h, UUID item)
    {
        m_h = h;
        m_item = item;
        m_loader = Field(h.Engine, "m_ScriptLoader");
        m_exe = Field(h.Engine, "m_ExeScheduler");
        m_loaderWork = m_loader.GetType().GetMethod("DoWork")!;
        m_exeWork = m_exe.GetType().GetMethod("DoWork")!;
        m_pending = m_exe.GetType().GetField("m_PendingEvents", BindingFlags.NonPublic | BindingFlags.Instance)!;
        HookPostedEvents();
    }

    /// <summary>
    /// Wraps the execution scheduler's work-arrived callback so <see cref="Tap" /> also runs the moment
    /// <c>PostEvent</c> has put a post in the pending list. A timer wake posts its event inside a pass
    /// (CheckSleepingScripts) and the same pass delivers it, so between-pass sampling would never see it;
    /// with the hook the timer's Completed is wrapped as it is posted, and the scheduler calls it when
    /// the handler finished or the event was dropped. The hook only observes: the original callback runs
    /// first and the passes are untouched.
    /// </summary>
    private void HookPostedEvents()
    {
        FieldInfo field = m_exe.GetType().GetField("m_WorkArrived", BindingFlags.NonPublic | BindingFlags.Instance)!;
        WorkArrivedDelegate original = (WorkArrivedDelegate)field.GetValue(m_exe) ?? (() => { });
        WorkArrivedDelegate hooked = () =>
        {
            original();
            Tap();
        };
        field.SetValue(m_exe, hooked);
    }

    /// <summary>Completed events in order: the type, and "ran" or "dropped".</summary>
    public IEnumerable<string> Log
    {
        get { lock (m_done) return m_done.Select(d => d.Type + (d.Ran ? " ran" : " dropped")).ToArray(); }
    }

    public bool Finished(SupportedEventList.Events type)
    {
        lock (m_done) return m_done.Any(d => d.Type == type);
    }

    public bool PumpUntil(Func<bool> done, TimeSpan cap)
    {
        var until = DateTime.UtcNow + cap;
        while (!done())
        {
            if (DateTime.UtcNow >= until) return false;
            if (!PumpOnce()) Thread.Sleep(1);
        }
        return true;
    }

    public void PumpFor(TimeSpan how)
    {
        var until = DateTime.UtcNow + how;
        while (DateTime.UtcNow < until)
            if (!PumpOnce()) Thread.Sleep(1);
    }

    /// <summary>One DoWork of the execution scheduler alone.</summary>
    public void ExePass()
    {
        m_exeWork.Invoke(m_exe, null);
        CheckRunning();
    }

    private bool PumpOnce()
    {
        object l = m_loaderWork.Invoke(m_loader, null);
        Tap();
        object e = m_exeWork.Invoke(m_exe, null);
        CheckRunning();
        return Pending(l) || Pending(e);
    }

    private void Tap()
    {
        object queue = m_pending.GetValue(m_exe)!;
        lock (queue)
        {
            foreach (object pe in (IEnumerable)queue)
            {
                var item = (UUID)pe.GetType().GetField("ItemId")!.GetValue(pe)!;
                var evt = (PostedEvent)pe.GetType().GetField("Evt")!.GetValue(pe)!;
                if (item != m_item || !m_seen.Add(evt)) continue;
                Action earlier = evt.Completed;
                evt.Completed = () =>
                {
                    bool ran = ReferenceEquals(RunningEvent(), evt);
                    lock (m_done) m_done.Add((evt.EventType, ran));
                    earlier?.Invoke();
                };
            }
        }
    }

    private void CheckRunning()
    {
        PostedEvent running = RunningEvent();
        if (running != null && !m_seen.Contains(running))
            throw new InvalidOperationException("an event ran that the tap did not see: " + running.EventType);
    }

    private object State()
    {
        object interp = m_h.InterpreterFor(m_item);
        return interp?.GetType().GetProperty("ScriptState")?.GetValue(interp);
    }

    private PostedEvent RunningEvent()
    {
        object state = State();
        return state == null ? null : (PostedEvent)state.GetType().GetField("RunningEvent")!.GetValue(state);
    }

    /// <summary>The script's own queue (RuntimeState.EventQueue), front first.</summary>
    public List<PostedEvent> Queue()
    {
        object state = State() ?? throw new InvalidOperationException("no interpreter");
        object lockObj = state.GetType().GetField("EventQueueLock")!.GetValue(state)!;
        var queue = (IEnumerable)state.GetType().GetField("EventQueue")!.GetValue(state)!;
        lock (lockObj) return queue.Cast<PostedEvent>().ToList();
    }

    private static object Field(object o, string name)
        => o.GetType().GetField(name, BindingFlags.NonPublic | BindingFlags.Instance)!.GetValue(o)!;

    private static bool Pending(object status)
        => (bool)(status.GetType().GetField("WorkIsPending")?.GetValue(status)
                  ?? status.GetType().GetProperty("WorkIsPending")?.GetValue(status)
                  ?? false);
}
