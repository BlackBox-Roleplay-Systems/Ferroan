// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The .NET 10 rules behind the G12 Scale row's two factor folds (Q498).
// The pin's llGetMaxScaleFactor and llGetMinScaleFactor
// (Source/Phlox.ScriptEngine/LSLSystemAPI.cs 2077-2091 and 2092-2109 at
// Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a) fold Math.Min over the
// group's parts and round with (float)Math.Round(value, 5); the port
// restates the runtime's answers as net_min, round5, max_scale_factor and
// min_scale_factor in crates/ferroan-scene/src/stored_scene.rs, and its
// unit tests pin them. The recording (fixtures/script-oracle/scale.txt)
// carries no NaN or zero-scale axis — every legitimate write clamps a NaN
// product to the limit maximum (TB355), and a zero axis exists only on a
// part admission never clamped — so this probe is the row's evidence for
// those states: it prints the corners the port's tests pin — failing when
// a corner differs from the rule column, as the cross-check does — and
// before extending them it cross-checks the transcribed fold expressions
// against the recording's eight fold answers (the root and physical
// sections), bit for bit. It also prints the two clamps SceneObjectPart.Resize
// (Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs 3304-3327)
// reaches for a NaN product: OpenMetaverse's Utils.Clamp
// (libopenmetaverse a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b,
// OpenMetaverse.Types/Utils.cs 87-90, the class Resize's
// `using OpenMetaverse;` resolves to) and the generic Util.Clamp<T> of
// Source/OpenSim.Framework/Util.cs 644-653 that Resize never calls. The
// fold expressions below are transcribed from the pin's lines cited
// above; the C# is not copied. New Ferroan code; it does not build
// Tranquillity.
//
// usage: dotnet run --project tools/scale-fold-oracle -- fixtures/script-oracle

using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;

if (args.Length != 1)
{
    Console.Error.WriteLine("usage: ScaleFoldOracle <fixtures/script-oracle directory>");
    return 2;
}

// The answers are tied to the runtime the script oracle builds and ran on
// (docs/found/Q498.md); any other refuses to speak for it, the way
// tools/culture-oracle pins its runtime. Re-probe after a runtime move
// before restating any answer below.
string description = RuntimeInformation.FrameworkDescription;
if (!description.Contains("10.0.14", StringComparison.Ordinal))
{
    Console.Error.WriteLine(
        $"runtime {description}: this probe answers for .NET 10.0.14, the runtime the row's recording and its fold unit tests were probed on (docs/found/Q498.md)");
    return 1;
}

// ---- the pin's two fold expressions, transcribed (single part) ----

static float MaxFold(float sx, float sy, float sz)
{
    float maxFactor = float.MaxValue;
    float fx = 64f / sx;
    float fy = 64f / sy;
    float fz = 64f / sz;
    maxFactor = Math.Min(maxFactor, Math.Min(fx, Math.Min(fy, fz)));
    return maxFactor == float.MaxValue ? 1f : (float)Math.Round(maxFactor, 5);
}

static float MinFold(float sx, float sy, float sz)
{
    float minFactor = float.MaxValue;
    float fx = sx / 0.01f;
    float fy = sy / 0.01f;
    float fz = sz / 0.01f;
    float partMin = Math.Min(fx, Math.Min(fy, fz));
    minFactor = Math.Min(minFactor, partMin);
    if (minFactor == float.MaxValue || minFactor <= 0f) return 1f;
    return (float)Math.Round(1f / minFactor, 5);
}

static string Bits(float f) => BitConverter.SingleToUInt32Bits(f).ToString("X8");

static string Show(float f)
{
    if (float.IsNaN(f)) return "NaN";
    if (f == 0.0f) return float.IsNegative(f) ? "-0" : "+0";
    if (float.IsPositiveInfinity(f)) return "+inf";
    if (float.IsNegativeInfinity(f)) return "-inf";
    return f.ToString("R", CultureInfo.InvariantCulture);
}

// F()'s exact text format (fixtures/script-oracle/scale.lsl 1-28): a sign,
// then either "0", "inf"/"-inf", "nan", or an integer mantissa and "p" an
// exponent, the value mantissa * 2^exponent with the mantissa in
// [8388608, 16777216) — exact for every float.
static bool TryParseF(string text, out float value)
{
    value = 0.0f;
    if (text == "nan") { value = float.NaN; return true; }
    if (text == "inf") { value = float.PositiveInfinity; return true; }
    if (text == "-inf") { value = float.NegativeInfinity; return true; }
    if (text == "+0") { value = 0.0f; return true; }
    if (text == "-0") { value = -0.0f; return true; }
    int p = text.IndexOf('p');
    if (p < 0) return false;
    string mantissaText = text[..p];
    string exponentText = text[(p + 1)..];
    bool negative = mantissaText.StartsWith('-');
    if (negative || mantissaText.StartsWith('+')) mantissaText = mantissaText[1..];
    if (!long.TryParse(mantissaText, NumberStyles.None, CultureInfo.InvariantCulture, out long mantissa)) return false;
    if (!int.TryParse(exponentText, NumberStyles.Integer, CultureInfo.InvariantCulture, out int exponent)) return false;
    // The mantissa carries at most 24 significant bits and the power of
    // two is exact, so the double product is exact and the cast back to
    // the float is exact.
    double wide = mantissa * Math.Pow(2.0, exponent);
    value = negative ? (float)-wide : (float)wide;
    return true;
}

Console.WriteLine($"runtime: {description}");
Console.WriteLine("pin: 7dbaf74dd6d4c520d31875b7e37a31fade29323a");
Console.WriteLine();

// ---- 1. Math.Min's corners, the rule net_min restates ----

Console.WriteLine("Math.Min corners (value, bits):");
{
    float nan = float.NaN;
    float pz = 0.0f, nz = -0.0f;
    float rnan = BitConverter.UInt32BitsToSingle(0x7FC00000);
    float pnan = BitConverter.UInt32BitsToSingle(0x7FC00001);
    float snan = BitConverter.UInt32BitsToSingle(0x7FA00000);
    (string, float, float)[] corners =
    {
        ("Min(NaN, 5)        ", Math.Min(nan, 5f), nan),
        ("Min(5, NaN)        ", Math.Min(5f, nan), nan),
        ("Min(NaN, NaN)      ", Math.Min(nan, nan), nan),
        ("Min(0x7FC00001, 5) ", Math.Min(pnan, 5f), pnan),
        ("Min(5, 0x7FC00001) ", Math.Min(5f, pnan), pnan),
        ("Min(payload, NaN)  ", Math.Min(pnan, rnan), pnan),
        ("Min(NaN, payload)  ", Math.Min(rnan, pnan), rnan),
        ("Min(SNaN, 5)       ", Math.Min(snan, 5f), snan),
        ("Min(+0, -0)        ", Math.Min(pz, nz), -0.0f),
        ("Min(-0, +0)        ", Math.Min(nz, pz), -0.0f),
        ("Min(+0, +0)        ", Math.Min(pz, pz), 0.0f),
        ("Min(-0, -0)        ", Math.Min(nz, nz), -0.0f),
    };
    foreach ((string label, float answer, float rule) in corners)
    {
        bool agree = BitConverter.SingleToUInt32Bits(answer) == BitConverter.SingleToUInt32Bits(rule);
        string note = agree ? "" : "   // NOTE: differs from the rule column";
        Console.WriteLine($"  {label} = {Show(answer),6} [{Bits(answer)}]{note}");
        // A corner that differs from the rule column fails the probe the way
        // the cross-check and the tie section below do: the rule column is
        // what the port's net_min and the recording's fold answers rest on,
        // so a divergence between the rule and the live runtime is a finding
        // to stop on, not an annotation to print past (the self-review of
        // 15b0c4bc4 raised the NOTE-only exit).
        if (!agree) return 1;
    }
    Console.WriteLine("  (the rule column is the pass-through rule: a NaN operand answers with");
    Console.WriteLine("   its own payload and sign, the first NaN argument answering when both");
    Console.WriteLine("   are NaN, and the two zeros answer -0 when either carries the negative");
    Console.WriteLine("   sign — Q345's committed corners. Note that this runtime's float.NaN");
    Console.WriteLine($"   constant is itself {Bits(nan)} (the negative quiet NaN), so a fold");
    Console.WriteLine("   seeded with the runtime's NaN answers that; Rust's f32::NAN is");
    Console.WriteLine("   0x7FC00000 and a fold seeded with it answers that. The fold answer's");
    Console.WriteLine("   NaN bits therefore follow whichever NaN the axis held — unobservable");
    Console.WriteLine("   through F(), which prints \"nan\" for every NaN, and through every");
    Console.WriteLine("   comparison, all of which are false for a NaN.)");
}
Console.WriteLine();

// ---- 2. The cross-check against the recording ----
// The transcribed folds must reproduce the recording's eight fold answers
// bit for bit before any corner below extends them. The states the script
// left each section, traced from the case order (fixtures/script-oracle/
// scale-cases.txt) and cited:
//   root #9/#10: <64, 1, 2> — case 8 (set_inf) answers <64, 1, 2> in the
//     recording: llSetScale clamps inf to 64 (LSLSystemAPI.cs 2043-2045)
//     and Resize's clamp holds it (SceneObjectPart.cs 3304-3327);
//   root #11: <0.75, 0.75, 0.75> — RND_MAX sets it (tools/script-oracle/
//     Sets/Scale.cs 110);
//   root #12: <1.9, 1.9, 1.9> — RND_MIN sets it (Scale.cs 111);
//   physical #9-#12: the untouched <2, 0.5, 1.25> — llSetScale no-ops
//     under UsesPhysics (LSLSystemAPI.cs 2042-2043), so every write in
//     the section leaves the section's initial scale.

Console.WriteLine("Cross-check: the recording's fold answers vs the transcribed folds:");
{
    (string Section, string Name, float Value)[] expected =
    {
        ("root", "factor_max_initial", MaxFold(64f, 1f, 2f)),
        ("root", "factor_min_initial", MinFold(64f, 1f, 2f)),
        ("root", "factor_round_max", MaxFold(0.75f, 0.75f, 0.75f)),
        ("root", "factor_round_min", MinFold(1.9f, 1.9f, 1.9f)),
        ("physical", "factor_max_initial", MaxFold(2f, 0.5f, 1.25f)),
        ("physical", "factor_min_initial", MinFold(2f, 0.5f, 1.25f)),
        ("physical", "factor_round_max", MaxFold(2f, 0.5f, 1.25f)),
        ("physical", "factor_round_min", MinFold(2f, 0.5f, 1.25f)),
    };
    string[] lines = File.ReadAllLines(Path.Combine(args[0], "scale.txt"));
    string section = "";
    int checkedCount = 0;
    foreach (string line in lines)
    {
        if (line.StartsWith("section "))
        {
            section = line["section ".Length..];
            continue;
        }
        if (!line.StartsWith("said ") || (section != "root" && section != "physical")) continue;
        string[] parts = line.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (parts.Length != 3) continue;
        string message = Encoding.UTF8.GetString(Convert.FromHexString(parts[2]));
        int space = message.IndexOf(' ');
        if (space < 0) continue;
        string name = message[..space];
        string answerText = message[(space + 1)..];
        var want = expected.FirstOrDefault(e => e.Section == section && e.Name == name);
        if (want.Name == null) continue;
        if (!TryParseF(answerText, out float got))
        {
            Console.Error.WriteLine($"{section} {name}: cannot parse the F() text '{answerText}'");
            return 1;
        }
        bool ok = BitConverter.SingleToUInt32Bits(got) == BitConverter.SingleToUInt32Bits(want.Value);
        Console.WriteLine(
            $"  {section} {name}: recorded {answerText} -> {Show(got)} [{Bits(got)}], fold -> {Show(want.Value)} [{Bits(want.Value)}] {(ok ? "match" : "MISMATCH")}");
        if (!ok) return 1;
        checkedCount++;
    }
    if (checkedCount != expected.Length)
    {
        Console.Error.WriteLine($"checked {checkedCount} of the {expected.Length} recorded fold answers");
        return 1;
    }
    Console.WriteLine($"  all {checkedCount} recorded fold answers reproduced bit for bit");
}
Console.WriteLine();

// ---- 3. The folds over the axes the recording cannot carry ----

Console.WriteLine("The transcribed folds over one varying axis (the others 2 and 4):");
{
    float nan = float.NaN;
    (string, float)[] axes =
    {
        ("NaN", nan),
        ("+0", 0.0f),
        ("-0", -0.0f),
        ("+inf", float.PositiveInfinity),
        ("-inf", float.NegativeInfinity),
        ("2", 2f),
        ("-2", -2f),
        ("0.75", 0.75f),
        ("1.9", 1.9f),
    };
    foreach ((string label, float axis) in axes)
    {
        float mx = MaxFold(axis, 2f, 4f);
        float mn = MinFold(axis, 2f, 4f);
        Console.WriteLine(
            $"  axis {label,5}: max = {Show(mx),12} [{Bits(mx)}]   min = {Show(mn),12} [{Bits(mn)}]");
    }
    Console.WriteLine("  (a NaN axis folds to NaN in both: the max fold's sentinel test is");
    Console.WriteLine("   false against it and the min fold's guard does not catch it; a zero");
    Console.WriteLine("   or negative axis answers 1 through the min fold's guard; the max");
    Console.WriteLine("   fold's sentinel answers 1 only while every part's fold stays at");
    Console.WriteLine("   float.MaxValue — a zero axis divides that one part to +inf or -inf,");
    Console.WriteLine("   but the group's answer is the minimum over all parts, so the sentinel");
    Console.WriteLine("   survives only when no part carries a finite axis.)");
}
Console.WriteLine();

// ---- 4. The two clamps Resize reaches for a NaN product ----

Console.WriteLine("The clamps (a NaN product, the nonphysical limits 0.001/256):");
{
    float nan = float.NaN;
    float min = 0.001f, max = 256f;
    // OpenMetaverse.Types/Utils.cs 87-90: the upper bound is tested first.
    float omClamp = (nan < max) ? (nan > min ? nan : min) : max;
    // OpenSim.Framework/Util.cs 644-653: the generic form, a different
    // class (Util, not Utils) that Resize never calls.
    float genericClamp = nan.CompareTo(max) > 0 ? max : (nan.CompareTo(min) < 0 ? min : nan);
    Console.WriteLine($"  OpenMetaverse Utils.Clamp(NaN, 0.001, 256)  = {Show(omClamp)} [{Bits(omClamp)}]   // value < max is false: the maximum answers — the recorded 256");
    Console.WriteLine($"  generic Util.Clamp<float>(NaN, 0.001, 256)  = {Show(genericClamp)} [{Bits(genericClamp)}]   // CompareTo says -1: the minimum would answer — the opposite");
    Console.WriteLine($"  NaN.CompareTo(5) = {nan.CompareTo(5f)}, 5.CompareTo(NaN) = {5f.CompareTo(nan)}");
    Console.WriteLine($"  OpenMetaverse's clamp over 5                = {Show((5f < max) ? (5f > min ? 5f : min) : max)}");
    Console.WriteLine($"  OpenMetaverse's clamp over the phys limits  = {Show((nan < 10f) ? (nan > 0.01f ? nan : 0.01f) : 10f)}   // 10, an actor's maximum (D244)");
}
Console.WriteLine();

// ---- 5. Math.Round's corners (round5): pass-through and ties ----

Console.WriteLine("Math.Round corners (the folds' (float)Math.Round(value, 5)):");
{
    float nan = float.NaN;
    Console.WriteLine($"  Round(NaN, 5)    = {Show((float)Math.Round(nan, 5))}");
    Console.WriteLine($"  Round(1/NaN, 5)  = {Show((float)Math.Round(1f / nan, 5))}");
    Console.WriteLine($"  Round(+inf, 5)   = {Show((float)Math.Round(float.PositiveInfinity, 5))}");
    Console.WriteLine($"  Round(-inf, 5)   = {Show((float)Math.Round(float.NegativeInfinity, 5))}");
    // The ties the recording cannot carry: 0.015625 is exact in f32
    // (2^-6), so its scaled product is exactly 1562.5 and the tie rule is
    // observable here. The transcription column restates round5's shape —
    // widen, scale by 1e5, Math.Round's default ToEven at the integer,
    // unscale, narrow — and must agree with the pin's own
    // (float)Math.Round(value, 5) bit for bit; the unit test
    // round5_rounds_to_five_places_and_passes_nan_and_infinity pins these
    // answers (docs/found/Q498.md).
    (string Label, float Value)[] ties =
    {
        ("Round(0.015625, 5)  ", 0.015625f),
        ("Round(-0.015625, 5) ", -0.015625f),
    };
    foreach ((string label, float value) in ties)
    {
        float pinShape = (float)Math.Round(value, 5);
        double wide = value;
        double scaled = wide * 1e5;
        float transcription = (float)(Math.Round(scaled) / 1e5);
        bool agree =
            BitConverter.SingleToUInt32Bits(pinShape)
            == BitConverter.SingleToUInt32Bits(transcription);
        Console.WriteLine(
            $"  {label} = {Show(pinShape),10} [{Bits(pinShape)}]   // scaled product {scaled.ToString("R", CultureInfo.InvariantCulture)}, ToEven answers the even neighbour");
        Console.WriteLine(
            $"    round5 transcription = {Show(transcription),10} [{Bits(transcription)}] {(agree ? "agrees with the pin's shape" : "MISMATCH — the pin's shape differs")}");
        if (!agree) return 1;
    }
}

return 0;
