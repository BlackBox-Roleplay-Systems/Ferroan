// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// numeric.txt: P4.F1.11's numeric helpers (Q345), five sections. "values": one
// llSay line per case in the exact text of the vector script's own F and V
// functions, for osApproxEquals (all six forms), osMax, osMin, osRound,
// osIsNotValidNumber, osIsUUID, osPerlinNoise2D, osUnixTimeToTimestamp,
// iwClampInt, iwClampFloat and iwVerifyType. "max-denied": osMax under
// Allow_osGetRezzingObject = false, the key the pin's copy-pasted gate reads
// (TB288), which stops the script. "perlin-off": osPerlinNoise2D under the
// master switch off, which stops it with the master-switch text.
// "max-other-key": Allow_osMax = false, the key a wrong port would read; osMax
// still answers, because the pin reads Allow_osGetRezzingObject and finds no
// line for it. "ungated-off": the master switch off with the six `os*` names the
// pin leaves ungated — osApproxEquals in all six of its forms, osMin, osRound,
// osIsNotValidNumber, osIsUUID and osUnixTimeToTimestamp, eleven lines — all of
// which answer, because the only body of the row carrying a bare OsslCheck() is
// osPerlinNoise2D's (12190) and the only one passing a key of its own is osMax's
// (12408). The three `iw*` names are ungated too but sit on the `iw` table,
// which this setting does not reach. numeric.lsl is the value script,
// numeric-cases.txt the name and expression of every said line, and the four
// gate scripts are written beside them, all from the same lists. The Rust compare in
// crates/ferroan-scripting/tests/numeric.rs replays every section on the
// Ferroan engine and reads the same text back.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class NumericSet : RecordingSet
    {
        public override string Name => "numeric";

        public override string Record(string revision, bool yengine) => RunNumeric(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("numeric.lsl", ExactScript(NumericCases)),
                ("numeric-cases.txt", CasesText(NumericCases)),
                ("numeric-max-denied.lsl", NumericMaxDeniedScript),
                ("numeric-perlin-off.lsl", NumericPerlinOffScript),
                ("numeric-max-other-key.lsl", NumericMaxOtherKeyScript),
                ("numeric-ungated-off.lsl", NumericUngatedOffScript),
            };
    }

    // ── Numeric helpers (P4.F1.11) ────────────────────────────────────────────

    // The P4.F1.11 cases (Q345), from the pure-function plan's F1.11 row. Every
    // float is said through F, so an answer one ulp off the pin's does not
    // match; every integer through (string). NaN, the two infinities and the
    // negative zero are made at run time (TB253: the pin's compiler cannot
    // compile a float literal that saturates to an infinity, and its constant
    // pool gives every 0.0 literal one sign).
    //
    // The osApproxEquals cases pin the two arithmetic widths the six bodies
    // use: the scalar forms compare in double (1.0e-6 is a double literal, so
    // `b + 1.0e-6` widens), the vector and rotation forms in float
    // (`Off(float, float, float)`), and the vector forms compare components,
    // not lengths (approx_vector_same_length is 0 for two unit axes of the
    // same length). A NaN answers 1 against itself, because both comparisons
    // are false. The osMax and osMin cases carry the NaN, the infinities and
    // the two zeros, which is where Math.Max and Math.Min differ from a
    // plain `a > b ? a : b`. osRound carries the AwayFromZero halves, the
    // ndigits <= 0 branch, and 20 against 15, which is the clamp: rounding
    // 0.1 to 15 digits answers 0.1 where 20 digits, unclamped, would answer
    // the double 0.1f is. osUnixTimeToTimestamp is exact text. iwVerifyType
    // carries every type constant, auto-detect in the pin's order (1, 2, 4,
    // 5, 6, then 3), the comma-count guards, and "1,024", which is an integer
    // to no culture and a float to en-US's AllowThousands.
    private static readonly (string Name, string Expr)[] NumericCases =
    {
        // osApproxEquals, the two scalar forms (LSLSystemAPI.cs 12284-12294)
        ("approx_float_equal", "(string)(osApproxEquals(1.0,1.0))"),
        ("approx_float_inside", "(string)(osApproxEquals(1.0,1.0000005))"),
        ("approx_float_outside", "(string)(osApproxEquals(1.0,1.000002))"),
        ("approx_float_margin_at", "(string)(osApproxEquals(0.0,1.0e-6))"),
        ("approx_float_margin_over", "(string)(osApproxEquals(0.0,2.0e-6))"),
        ("approx_float_margin_under", "(string)(osApproxEquals(0.0,0.0 - 2.0e-6))"),
        ("approx_float_margin_negative", "(string)(osApproxEquals(1.0,1.000002,-1.0e-6))"),
        ("approx_float_margin_negative_inside", "(string)(osApproxEquals(1.0,1.0000005,-1.0e-6))"),
        ("approx_float_margin_wide", "(string)(osApproxEquals(1.0,2.0,1.5))"),
        ("approx_float_margin_zero", "(string)(osApproxEquals(1.0,1.0000005,0.0))"),
        ("approx_float_integers", "(string)(osApproxEquals(1,2))"),
        ("approx_float_integers_equal", "(string)(osApproxEquals(1,1))"),
        ("approx_float_nan", "(string)(osApproxEquals(" + Nan + "," + Nan + "))"),
        ("approx_float_nan_one", "(string)(osApproxEquals(" + Nan + ",1.0))"),
        ("approx_float_one_nan", "(string)(osApproxEquals(1.0," + Nan + "))"),
        ("approx_float_inf_same", "(string)(osApproxEquals(" + Inf + "," + Inf + "))"),
        ("approx_float_inf_opposite", "(string)(osApproxEquals(" + Inf + ",0.0 - " + Inf + "))"),
        ("approx_float_neg_zero", "(string)(osApproxEquals(" + NegZero + ",0.0))"),
        // osApproxEquals, the vector forms (12297-12300, the helper at 12316-12320)
        ("approx_vector_equal", "(string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.0>))"),
        ("approx_vector_inside", "(string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.0000005>))"),
        ("approx_vector_outside", "(string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.000002>))"),
        ("approx_vector_same_length", "(string)(osApproxEquals(<1.0,0.0,0.0>,<0.0,1.0,0.0>))"),
        ("approx_vector_margin", "(string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.5>,1.0))"),
        ("approx_vector_margin_outside", "(string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,4.5>,1.0))"),
        ("approx_vector_margin_negative", "(string)(osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.5>,-1.0))"),
        ("approx_vector_nan", "(string)(osApproxEquals(<" + Nan + ",0.0,0.0>,<" + Nan + ",0.0,0.0>))"),
        ("approx_vector_inf", "(string)(osApproxEquals(<" + Inf + ",0.0,0.0>,<" + Inf + ",0.0,0.0>))"),
        // osApproxEquals, the rotation forms (12303-12306, all four components)
        ("approx_rotation_equal", "(string)(osApproxEquals(ZERO_ROTATION,ZERO_ROTATION))"),
        ("approx_rotation_inside", "(string)(osApproxEquals(ZERO_ROTATION,<0.0,0.0,0.0,0.9999995>))"),
        ("approx_rotation_outside", "(string)(osApproxEquals(ZERO_ROTATION,<0.0,0.0,0.0,0.999>))"),
        ("approx_rotation_w_only", "(string)(osApproxEquals(<1.0,0.0,0.0,0.0>,<1.0,0.0,0.0,0.0>))"),
        ("approx_rotation_margin", "(string)(osApproxEquals(ZERO_ROTATION,<0.0,0.0,0.0,0.999>,0.01))"),
        ("approx_rotation_margin_negative", "(string)(osApproxEquals(ZERO_ROTATION,<0.0,0.0,0.0,0.999>,-0.01))"),
        // osMax and osMin (12406-12415)
        ("max_plain", "F(osMax(1.0,2.0))"),
        ("max_reversed", "F(osMax(2.0,1.0))"),
        ("max_equal", "F(osMax(1.5,1.5))"),
        ("max_negative", "F(osMax(-1.0,-2.0))"),
        ("max_nan_first", "F(osMax(" + Nan + ",1.0))"),
        ("max_nan_second", "F(osMax(1.0," + Nan + "))"),
        ("max_nan_both", "F(osMax(" + Nan + "," + Nan + "))"),
        ("max_inf", "F(osMax(" + Inf + ",0.0 - " + Inf + "))"),
        ("max_neg_inf", "F(osMax(0.0 - " + Inf + ",0.0 - " + Inf + "))"),
        ("max_zero_signs", "F(osMax(0.0," + NegZero + "))"),
        ("max_zero_signs_reversed", "F(osMax(" + NegZero + ",0.0))"),
        ("min_plain", "F(osMin(1.0,2.0))"),
        ("min_reversed", "F(osMin(2.0,1.0))"),
        ("min_equal", "F(osMin(1.5,1.5))"),
        ("min_negative", "F(osMin(-1.0,-2.0))"),
        ("min_nan_first", "F(osMin(" + Nan + ",1.0))"),
        ("min_nan_second", "F(osMin(1.0," + Nan + "))"),
        ("min_inf", "F(osMin(0.0," + Inf + "))"),
        ("min_neg_inf", "F(osMin(" + Inf + ",0.0 - " + Inf + "))"),
        ("min_zero_signs", "F(osMin(0.0," + NegZero + "))"),
        // osRound (12428-12432)
        ("round_ndigits_neg_one", "F(osRound(2.5,-1))"),
        ("round_ndigits_neg_five", "F(osRound(2.5,-5))"),
        ("round_ndigits_zero", "F(osRound(2.5,0))"),
        ("round_ndigits_zero_half", "F(osRound(0.5,0))"),
        ("round_ndigits_zero_neg_half", "F(osRound(-0.5,0))"),
        ("round_ndigits_one", "F(osRound(12.34,1))"),
        ("round_ndigits_two", "F(osRound(123.456,2))"),
        ("round_ndigits_two_half", "F(osRound(0.125,2))"),
        ("round_ndigits_two_neg_half", "F(osRound(-0.125,2))"),
        ("round_ndigits_two_third", "F(osRound(0.135,2))"),
        ("round_float_widening", "F(osRound(1.005,2))"),
        ("round_ndigits_big", "F(osRound(12345678.0,2))"),
        ("round_ndigits_fifteen", "F(osRound(0.1,15))"),
        ("round_ndigits_sixteen", "F(osRound(0.1,16))"),
        ("round_ndigits_twenty", "F(osRound(0.1,20))"),
        ("round_ndigits_twenty_small", "F(osRound(0.000123456789,20))"),
        ("round_ndigits_twenty_negative", "F(osRound(-0.1,20))"),
        ("round_nan", "F(osRound(" + Nan + ",2))"),
        ("round_pos_inf", "F(osRound(" + Inf + ",2))"),
        ("round_neg_inf", "F(osRound(0.0 - " + Inf + ",2))"),
        ("round_zero", "F(osRound(0.0,2))"),
        // osIsNotValidNumber (12331-12336)
        ("not_valid_finite", "(string)(osIsNotValidNumber(1.5))"),
        // The negative finite is the case that tells the pin's rule apart from
        // the looser one: `float.IsNegativeInfinity(v)` is false for -1.5, so
        // the pin answers 0, while a body that tested the sign alone would
        // answer 2. No other case here does — -0.0 is not less than 0.0, and
        // the two infinities are the answers 2 and 3 already.
        ("not_valid_neg_finite", "(string)(osIsNotValidNumber(-1.5))"),
        ("not_valid_zero", "(string)(osIsNotValidNumber(0.0))"),
        ("not_valid_neg_zero", "(string)(osIsNotValidNumber(" + NegZero + "))"),
        ("not_valid_nan", "(string)(osIsNotValidNumber(" + Nan + "))"),
        ("not_valid_pos_inf", "(string)(osIsNotValidNumber(" + Inf + "))"),
        ("not_valid_neg_inf", "(string)(osIsNotValidNumber(0.0 - " + Inf + "))"),
        // osIsUUID (12340-12342)
        ("is_uuid_real", "(string)(osIsUUID(\"550e8400-e29b-41d4-a716-446655440000\"))"),
        ("is_uuid_empty", "(string)(osIsUUID(\"\"))"),
        ("is_uuid_36_bad", "(string)(osIsUUID(\"xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx\"))"),
        ("is_uuid_undashed", "(string)(osIsUUID(\"550e8400e29b41d4a716446655440000\"))"),
        ("is_uuid_undashed_short", "(string)(osIsUUID(\"550e8400e29b41d4a7164466554400\"))"),
        ("is_uuid_braced", "(string)(osIsUUID(\"{550e8400-e29b-41d4-a716-446655440000}\"))"),
        ("is_uuid_upper", "(string)(osIsUUID(\"550E8400-E29B-41D4-A716-446655440000\"))"),
        ("is_uuid_padded", "(string)(osIsUUID(\"  550e8400-e29b-41d4-a716-446655440000  \"))"),
        ("is_uuid_nil", "(string)(osIsUUID(\"00000000-0000-0000-0000-000000000000\"))"),
        ("is_uuid_short", "(string)(osIsUUID(\"550e8400-e29b-41d4-a716\"))"),
        ("is_uuid_bad_hex", "(string)(osIsUUID(\"550e8400-e29b-41d4-a716-44665544000g\"))"),
        // osPerlinNoise2D (12188-12191, TerrainUtil.cs 110-121)
        ("perlin_zero_octaves", "F(osPerlinNoise2D(0.5,0.5,0,0.5))"),
        ("perlin_neg_octaves", "F(osPerlinNoise2D(0.5,0.5,-3,0.5))"),
        ("perlin_one_octave", "F(osPerlinNoise2D(0.5,0.5,1,0.5))"),
        ("perlin_two_octaves", "F(osPerlinNoise2D(0.5,0.5,2,0.5))"),
        ("perlin_three_octaves", "F(osPerlinNoise2D(1.25,-3.75,3,0.25))"),
        ("perlin_origin", "F(osPerlinNoise2D(0.0,0.0,2,0.5))"),
        ("perlin_persistence_one", "F(osPerlinNoise2D(2.5,7.5,3,1.0))"),
        ("perlin_persistence_irregular", "F(osPerlinNoise2D(0.5,0.5,2,0.3))"),
        // The same persistence past the second octave (Q345). At two octaves the
        // amplitudes are 1 and 0.3, which `Math.Pow(persistence, i)` and an
        // `amplitude *= persistence` accumulation give identically; from the
        // fourth they differ in the last double bits, so this is the first
        // recorded case that walks a persistence which is not an exact power of
        // two past its first step (TerrainUtil.cs 117).
        ("perlin_persistence_irregular_deep", "F(osPerlinNoise2D(0.5,0.5,4,0.3))"),
        ("perlin_large", "F(osPerlinNoise2D(1000.5,-2000.25,2,0.5))"),
        ("perlin_negative_point", "F(osPerlinNoise2D(-0.75,12.5,2,0.5))"),
        // The counts above stop at three and `script.perlin-octaves` admits up
        // to 1,024 (Q345), so four more tie the chain to the pin inside the
        // range the bound allows and not only below it. At x = y = 0.5 neither
        // saturating cast is reached below 24 octaves: the `y * 749` term of
        // `Noise` (TerrainUtil.cs 73) leaves the int range from 24 up and
        // `integer_X` (93) from 33 up, so 8 and 16 are ordinary noise, 32 is
        // past the first of the two, and 1,024 is the cap, where the pin's own
        // sum is already non-finite (docs/found/Q345.md).
        ("perlin_eight_octaves", "F(osPerlinNoise2D(0.5,0.5,8,0.5))"),
        ("perlin_sixteen_octaves", "F(osPerlinNoise2D(0.5,0.5,16,0.5))"),
        ("perlin_thirty_two_octaves", "F(osPerlinNoise2D(0.5,0.5,32,0.5))"),
        ("perlin_at_the_cap", "F(osPerlinNoise2D(0.5,0.5,1024,0.5))"),
        // The boundary cells of the noise chain (Q345, first-pass review).
        // `SmoothedNoise1`'s ±1 is double arithmetic on the widened cell
        // (TerrainUtil.cs 78-84) and `Noise`'s `(int)` casts saturate the
        // result (71-76), while `InterpolatedNoise`'s own `integer_X + 1`
        // (101-102) is the int sum that wraps. A cell at either end of the
        // int range tells the two rules apart: at x = y = 1.0 the cell
        // reaches 2147483647 at octave 31, where `x * 2^31` saturates, and at
        // 33 octaves octave 32's saturated coordinate leaves a "fractional"
        // part of 2147483649 that `Interpolate` carries through twice, so one
        // differing neighbour cell answers of order 10^9 apart. x = -1.0 walks
        // the same path at `int.MinValue`, reached exactly at octave 31 and
        // saturated at 32, whose -1 neighbour the pin saturates back to it.
        // At 32 octaves with persistence 0.5 the boundary octave's amplitude
        // is 2^-31 and the two rules still agree in the float, so the
        // unit-amplitude case at 32 octaves puts that octave's amplitude at 1
        // with both fractions exactly 1, where its term is the smoothed cell
        // `SmoothedNoise1(int.MinValue, int.MinValue)` itself.
        ("perlin_boundary_upper", "F(osPerlinNoise2D(1.0,1.0,33,0.5))"),
        ("perlin_boundary_lower", "F(osPerlinNoise2D(-1.0,1.0,33,0.5))"),
        ("perlin_boundary_unit_amplitude", "F(osPerlinNoise2D(1.0,1.0,32,1.0))"),
        // osUnixTimeToTimestamp (12568-12570, Util.cs 185-186 and 1170-1172)
        ("timestamp_epoch", "osUnixTimeToTimestamp(0)"),
        ("timestamp_neg_one", "osUnixTimeToTimestamp(-1)"),
        ("timestamp_day", "osUnixTimeToTimestamp(86400)"),
        ("timestamp_modern", "osUnixTimeToTimestamp(1700000000)"),
        ("timestamp_2038", "osUnixTimeToTimestamp(2147483647)"),
        ("timestamp_int_min", "osUnixTimeToTimestamp(-2147483647 - 1)"),
        // iwClampInt and iwClampFloat (18472-18483)
        ("clamp_int_equal", "(string)(iwClampInt(5,3,3))"),
        ("clamp_int_inside", "(string)(iwClampInt(5,1,10))"),
        ("clamp_int_below", "(string)(iwClampInt(0,1,10))"),
        ("clamp_int_above", "(string)(iwClampInt(20,1,10))"),
        ("clamp_int_reversed", "(string)(iwClampInt(5,7,2))"),
        ("clamp_int_reversed_above", "(string)(iwClampInt(100,7,2))"),
        ("clamp_int_reversed_below", "(string)(iwClampInt(0,7,2))"),
        ("clamp_int_reversed_equal", "(string)(iwClampInt(5,2,2))"),
        ("clamp_int_negative_range", "(string)(iwClampInt(-5,-10,-1))"),
        ("clamp_int_int_min", "(string)(iwClampInt(-2147483647 - 1,-2147483647 - 1,2147483647))"),
        ("clamp_int_int_max", "(string)(iwClampInt(2147483647,-2147483647 - 1,2147483647))"),
        ("clamp_int_reversed_bounds", "(string)(iwClampInt(2147483647,2147483647,-2147483647 - 1))"),
        ("clamp_float_equal", "F(iwClampFloat(5.0,3.0,3.0))"),
        ("clamp_float_inside", "F(iwClampFloat(5.0,1.0,10.0))"),
        ("clamp_float_below", "F(iwClampFloat(0.0,1.0,10.0))"),
        ("clamp_float_above", "F(iwClampFloat(20.0,1.0,10.0))"),
        ("clamp_float_reversed", "F(iwClampFloat(5.0,7.0,2.0))"),
        ("clamp_float_reversed_above", "F(iwClampFloat(100.0,7.0,2.0))"),
        ("clamp_float_reversed_below", "F(iwClampFloat(0.0,7.0,2.0))"),
        ("clamp_float_nan_value", "F(iwClampFloat(" + Nan + ",1.0,2.0))"),
        ("clamp_float_nan_min", "F(iwClampFloat(1.0," + Nan + ",2.0))"),
        ("clamp_float_nan_bounds", "F(iwClampFloat(1.0," + Nan + "," + Nan + "))"),
        ("clamp_float_zero_signs", "F(iwClampFloat(0.0," + NegZero + "," + NegZero + "))"),
        ("clamp_float_inf_above", "F(iwClampFloat(" + Inf + ",1.0,2.0))"),
        ("clamp_float_inf_bounds", "F(iwClampFloat(1.5,0.0 - " + Inf + "," + Inf + "))"),
        // iwVerifyType (18350-18376, SlConst.cs 409-415)
        ("verify_integer", "(string)(iwVerifyType(\"42\",1))"),
        ("verify_integer_plus", "(string)(iwVerifyType(\"+42\",1))"),
        ("verify_integer_padded", "(string)(iwVerifyType(\"  42  \",1))"),
        ("verify_integer_overflow", "(string)(iwVerifyType(\"2147483648\",1))"),
        ("verify_integer_thousands", "(string)(iwVerifyType(\"1,024\",1))"),
        ("verify_integer_float_text", "(string)(iwVerifyType(\"4.5\",1))"),
        ("verify_float", "(string)(iwVerifyType(\"4.5\",2))"),
        ("verify_float_integer_text", "(string)(iwVerifyType(\"42\",2))"),
        ("verify_float_thousands", "(string)(iwVerifyType(\"1,024\",2))"),
        ("verify_float_exponent", "(string)(iwVerifyType(\"1e5\",2))"),
        ("verify_float_word", "(string)(iwVerifyType(\"NaN\",2))"),
        ("verify_string", "(string)(iwVerifyType(\"anything\",3))"),
        ("verify_string_empty", "(string)(iwVerifyType(\"\",3))"),
        ("verify_key", "(string)(iwVerifyType(\"550e8400-e29b-41d4-a716-446655440000\",4))"),
        ("verify_key_undashed", "(string)(iwVerifyType(\"550e8400e29b41d4a716446655440000\",4))"),
        ("verify_key_bad", "(string)(iwVerifyType(\"not-a-key\",4))"),
        ("verify_vector", "(string)(iwVerifyType(\"<1.0,2.0,3.0>\",5))"),
        ("verify_vector_bare", "(string)(iwVerifyType(\"1.0,2.0,3.0\",5))"),
        ("verify_vector_one_comma", "(string)(iwVerifyType(\"<1.0,2.0>\",5))"),
        ("verify_vector_three_commas", "(string)(iwVerifyType(\"<1.0,2.0,3.0,4.0>\",5))"),
        ("verify_vector_bad_components", "(string)(iwVerifyType(\"<a,b,c>\",5))"),
        ("verify_vector_two_commas_bad", "(string)(iwVerifyType(\"<,,>\",5))"),
        ("verify_rotation", "(string)(iwVerifyType(\"<1.0,2.0,3.0,4.0>\",6))"),
        ("verify_rotation_bare", "(string)(iwVerifyType(\"1.0,2.0,3.0,4.0\",6))"),
        ("verify_rotation_two_commas", "(string)(iwVerifyType(\"<1.0,2.0,3.0>\",6))"),
        ("verify_rotation_four_commas", "(string)(iwVerifyType(\"1,2,3,4,5\",6))"),
        ("verify_rotation_bad_components", "(string)(iwVerifyType(\"<a,b,c,d>\",6))"),
        ("verify_auto_integer", "(string)(iwVerifyType(\"42\",0))"),
        ("verify_auto_float", "(string)(iwVerifyType(\"4.5\",0))"),
        ("verify_auto_key", "(string)(iwVerifyType(\"550e8400-e29b-41d4-a716-446655440000\",0))"),
        ("verify_auto_vector", "(string)(iwVerifyType(\"<1.0,2.0,3.0>\",0))"),
        ("verify_auto_rotation", "(string)(iwVerifyType(\"<1.0,2.0,3.0,4.0>\",0))"),
        ("verify_auto_string", "(string)(iwVerifyType(\"hello\",0))"),
        ("verify_auto_empty", "(string)(iwVerifyType(\"\",0))"),
        ("verify_auto_thousands", "(string)(iwVerifyType(\"1,024\",0))"),
        ("verify_unknown_type", "(string)(iwVerifyType(\"42\",7))"),
        ("verify_negative_type", "(string)(iwVerifyType(\"42\",-1))"),
        ("verify_large_type", "(string)(iwVerifyType(\"42\",2147483647))"),
    };

    // The assets the four gate runs rez with, for the same reason as
    // OsslAsset and KillAsset: a stopped run's shout carries the asset id
    // (Q418), and the harness's asset service is shared by every run of one
    // process, so each section takes its own. No other set uses any of them.
    private static readonly UUID NumericMaxAsset = new("00000000-0000-0000-0000-000000003451");
    private static readonly UUID NumericPerlinAsset = new("00000000-0000-0000-0000-000000003452");
    private static readonly UUID NumericOtherKeyAsset = new("00000000-0000-0000-0000-000000003453");
    private static readonly UUID NumericUngatedAsset = new("00000000-0000-0000-0000-000000003454");

    // osMax under `Allow_osGetRezzingObject = false`. The pin's gate reads the
    // key the body passes (LSLSystemAPI.cs 12406-12410, TB288), finds
    // AllowedControl 0 and throws "osGetRezzingObject disabled in region
    // configuration" (OsslGate.cs 213); the tick catch stops the script.
    private const string NumericMaxDeniedScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        float f = osMax(1.5, 2.5);\n"
        + "        llSay(0, \"after \" + (string)f);\n"
        + "    }\n}\n";

    // osPerlinNoise2D under the master switch off. Its body calls the bare
    // OsslCheck() (LSLSystemAPI.cs 12188-12191), so the gate throws the
    // master-switch text before the noise runs.
    private const string NumericPerlinOffScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        float f = osPerlinNoise2D(0.5, 0.5, 2, 0.5);\n"
        + "        llSay(0, \"after \" + (string)f);\n"
        + "    }\n}\n";

    // `Allow_osMax = false`, the key a port that read the function's own name
    // would consult. The pin reads `osGetRezzingObject`, finds no line for it,
    // falls through to the threat test and passes at threat None, so both
    // calls answer and the script finishes.
    private const string NumericMaxOtherKeyScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"max \" + (string)osMax(1.5, 2.5));\n"
        + "        llSay(0, \"min \" + (string)osMin(1.5, 2.5));\n"
        + "    }\n}\n";

    // The master switch off with the six `os*` names of this row the pin leaves
    // ungated. The re-read the row's fourth self-review asked for:
    // LSLSystemAPI.cs 12284-12287, 12290-12294, 12297-12298, 12300-12301,
    // 12303-12304, 12306-12307, 12331-12337, 12340-12343, 12413-12416,
    // 12428-12433 and 12568-12571, and every one of those bodies' own doc
    // comment says "ungated upstream". `osApproxEquals` is six C# bodies behind
    // one Ferroan entry, so all six forms are recorded and the other five names
    // are one call each. Gating any of them on the master switch would stop this
    // script, and the section would record a kill instead of eleven answers.
    private const string NumericUngatedOffScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"approx_float \" + (string)osApproxEquals(1.0, 1.0));\n"
        + "        llSay(0, \"approx_float_margin \" + (string)osApproxEquals(1.0, 1.0, 0.5));\n"
        + "        llSay(0, \"approx_vector \" + (string)osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.0>));\n"
        + "        llSay(0, \"approx_vector_margin \" + (string)osApproxEquals(<1.0,2.0,3.0>,<1.0,2.0,3.0>,1.0));\n"
        + "        llSay(0, \"approx_rotation \" + (string)osApproxEquals(<1.0,0.0,0.0,0.0>,<1.0,0.0,0.0,0.0>));\n"
        + "        llSay(0, \"approx_rotation_margin \" + (string)osApproxEquals(<1.0,0.0,0.0,0.0>,<1.0,0.0,0.0,0.0>,0.01));\n"
        + "        llSay(0, \"min \" + (string)osMin(1.5, 2.5));\n"
        + "        llSay(0, \"round \" + (string)osRound(2.5, 0));\n"
        + "        llSay(0, \"not_valid \" + (string)osIsNotValidNumber(1.5));\n"
        + "        llSay(0, \"is_uuid \" + (string)osIsUUID(\"550e8400-e29b-41d4-a716-446655440000\"));\n"
        + "        llSay(0, \"timestamp \" + osUnixTimeToTimestamp(0));\n"
        + "    }\n}\n";

    private static string RunNumeric(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "section values");
        AppendSaidCases(sb, yengine, "numeric", ExactScript(NumericCases), NumericCases.Length);

        Line(sb, "section max-denied");
        AppendGateSection(sb, yengine, "max-denied",
            cfg => cfg.AddConfig("OSSL").Set("Allow_osGetRezzingObject", "false"),
            NumericMaxDeniedScript, NumericMaxAsset, kill: true);

        Line(sb, "section perlin-off");
        AppendGateSection(sb, yengine, "perlin-off",
            cfg => cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false"),
            NumericPerlinOffScript, NumericPerlinAsset, kill: true);

        Line(sb, "section max-other-key");
        AppendGateSection(sb, yengine, "max-other-key",
            cfg => cfg.AddConfig("OSSL").Set("Allow_osMax", "false"),
            NumericMaxOtherKeyScript, NumericOtherKeyAsset, kill: false, says: 2);

        Line(sb, "section ungated-off");
        AppendGateSection(sb, yengine, "ungated-off",
            cfg => cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false"),
            NumericUngatedOffScript, NumericUngatedAsset, kill: false, says: 11);
        return sb.ToString();
    }

    /// <summary>
    /// One gate section: rez <paramref name="script"/> with <paramref name="asset"/> under
    /// <paramref name="configure"/>, and record what it said. A stopped run
    /// (<paramref name="kill"/>) pumps until the engine killed it and writes the
    /// status and the run-queue check; an answered one pumps until it said
    /// <paramref name="says"/> lines and waits, and writes its run state.
    /// </summary>
    private static void AppendGateSection(StringBuilder sb, bool yengine, string section,
        Action<IConfigSource> configure, string script, UUID asset, bool kill, int says = 0)
    {
        using var h = new SchedulerHarness(configure, withYEngine: yengine);
        RequireEngines(h, yengine);
        Line(sb, "engine " + h.Engine.Name);
        UUID item = h.RezScript(script, asset);
        var tap = new EventTap(h, item);
        bool reached = kill
            ? tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap)
            : tap.PumpUntil(() => h.SaidOn.Count >= says && h.RunStateOf(item) == "Waiting", Cap);
        if (!reached)
            throw new InvalidOperationException("the " + section + " script did not reach its end: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        bool onRunQueue = h.IsOnRunQueue(item);
        if (kill)
        {
            if (!status.Contains("RunState=Killed") || !status.Contains("GeneralEnable=False"))
                throw new InvalidOperationException("the " + section + " script's status is " + status);
            if (onRunQueue)
                throw new InvalidOperationException("the " + section + " script is still on the run queue");
        }
        else if (h.RunStateOf(item) != "Waiting")
        {
            throw new InvalidOperationException("the " + section + " script is " + h.RunStateOf(item));
        }

        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "asset " + asset);
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        if (kill)
        {
            Line(sb, "status " + status);
            Line(sb, "on-run-queue " + (onRunQueue ? "true" : "false"));
        }
        else
        {
            Line(sb, "run-state " + h.RunStateOf(item));
        }
    }
}
