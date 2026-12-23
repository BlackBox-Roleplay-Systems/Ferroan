// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The .NET parse-and-spell surface Q448's landmark text rests on
// (P4.G6.2, the inventory edits and the inventory data request).
//
// The pin reads a landmark asset's text at
// `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 5922-5940 (Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`): three
// `float.Parse(parts[i], CultureInfo.InvariantCulture)` calls at 5931-5933
// inside a `try` whose `catch` posts `string.Empty` (5948), one
// `ulong.TryParse(parts[1], out handle)` at 5938, and one `pos.ToString()` at
// 5946 whose components are OpenMetaverse `Vector3`'s floats. Ferroan's port
// (`crates/ferroan-scene/src/inventory_edits.rs`: `dotnet_single_parse`,
// `dotnet_ulong_parse` and `dotnet_single`) answers the same three surfaces
// with hand-written rules, and this tool re-derives the rules' tables from a
// run of the runtime's own rather than resting on the record in
// `docs/found/Q448.md`.
//
// Three tables are committed in this file and compared against the run:
//
// - `ParseTable`, what `float.Parse(token, invariant)` answers for each token
//   the landmark walk can hand it, as the parsed value's own invariant spelling
//   or as `threw <type>`. Of its 43 rows, 24 the port accepts with it — including
//   the case-insensitive `NaN` and `Infinity` and the exponent's accepted shapes,
//   one optional sign and then digits — 16 the runtime refuses and the port
//   refuses with it (`INF`, `0x10`, `1_000`, the empty token, `"."`, `"1.2.3"`,
//   and the ten exponent shapes carrying a second sign, a sign after the first
//   digit, or no digit at all), and **the three the runtime accepts and the port
//   does not**: `1,500`, `1,5` and `12,345,678.5`, which the runtime's
//   `NumberStyles.Float | NumberStyles.AllowThousands` accepts and the port
//   malforms — the divergence
//   [D-Q448-dotnet-parse-leniency](../../../docs/decisions/D-Q448-dotnet-parse-leniency.md)
//   records, and the same union is why the exponent rows above it are
//   accepted too: `Number` alone excludes `AllowExponent` and `Float` alone
//   excludes `AllowThousands`. The three counts are read off the table, not
//   written beside it.
// - `SpellTable`, what `float.ToString(invariant)` answers for each single the
//   answer text can carry, including the two boundaries the rule turns on:
//   `123456789` fixed and `1234567890` scientific, `0.0001` fixed and
//   `0.00001` scientific.
// - `UnsignedTable`, what `ulong.TryParse(token, out _)` answers under the
//   default `NumberStyles.Integer`, where the port and the runtime agree on
//   every token measured and so needed no decision entry.
//
// `TheBoundaryRule` then checks the rule itself rather than its samples: over
// every exponent from -9 to 12 and three mantissas, `E` appears in the printed
// form exactly when the exponent is below -4 or above 8. A runtime that moved
// either boundary reddens that line and the two sample lines beside it.
//
// The answers are the runtime's, not the pin's and not a package's: nothing
// here is restored or referenced, so `dotnet run --project tools/single-oracle`
// builds and runs it from the task-owned SDK alone. The pin is cited as the
// consumer of the surface, not as something this tool builds. A FAIL line names
// the row that differs and the program exits non-zero on any FAIL.

using System;
using System.Globalization;

internal static class Program
{
    private static int s_failures;

    /// Tokens the landmark walk can hand `float.Parse`, and what the runtime
    /// answers for each: the parsed value's invariant spelling, or the exception
    /// the pin's `catch` would take.
    private static readonly (string Token, string Answer)[] ParseTable =
    {
        ("128.5", "128.5"),
        (" 128.5 ", "128.5"),
        ("+128.5", "128.5"),
        ("-128.5", "-128.5"),
        ("12345.6789", "12345.679"),
        ("123456789", "123456790"),
        ("1234567890", "1.234568E+09"),
        ("0.0001", "0.0001"),
        ("0.00001", "1E-05"),
        ("0.00009999", "9.999E-05"),
        ("1.2345e-4", "0.00012345"),
        ("1e5", "100000"),
        ("1E5", "100000"),
        ("1e+5", "100000"),
        ("1e-5", "1E-05"),
        ("NaN", "NaN"),
        ("nan", "NaN"),
        ("NAN", "NaN"),
        ("Infinity", "Infinity"),
        ("infinity", "Infinity"),
        ("-Infinity", "-Infinity"),
        // The three group-separated tokens the runtime accepts and the port
        // malforms, the divergence D-Q448-dotnet-parse-leniency records.
        ("1,500", "1500"),
        ("1,5", "15"),
        ("12,345,678.5", "12345678"),
        // The six the runtime refuses and the port refuses with it.
        ("INF", "threw FormatException"),
        ("0x10", "threw FormatException"),
        ("1_000", "threw FormatException"),
        ("", "threw FormatException"),
        (".", "threw FormatException"),
        ("1.2.3", "threw FormatException"),
        // The exponent's grammar is `[eE][+-]?[0-9]+`: one optional sign, then
        // digits, then nothing. The port's first exponent arm took `'+'`
        // unconditionally and `'-'` whenever no exponent digit had been seen, so
        // all ten below parsed here; these rows are what the runtime answers, and
        // the port now refuses every one of them.
        ("1e++5", "threw FormatException"),
        ("1e+-5", "threw FormatException"),
        ("1e-+5", "threw FormatException"),
        ("1e--5", "threw FormatException"),
        ("1e5+", "threw FormatException"),
        ("1e5-", "threw FormatException"),
        ("1e+5+5", "threw FormatException"),
        ("1e-5-5", "threw FormatException"),
        ("1e+", "threw FormatException"),
        ("1e-", "threw FormatException"),
        // The five inside the grammar, which the port must keep accepting.
        ("1e+05", "100000"),
        ("-1e-5", "-1E-05"),
        ("1E-5", "1E-05"),
    };

    /// The singles the answer text can carry, and what the runtime prints for
    /// each. The two pairs at the boundaries are the rule's own witnesses.
    private static readonly (float Value, string Printed)[] SpellTable =
    {
        (0.0001f, "0.0001"),
        (0.00001f, "1E-05"),
        (0.00009999f, "9.999E-05"),
        (1.2345e-4f, "0.00012345"),
        (-0.0001234f, "-0.0001234"),
        (0.1f, "0.1"),
        (1.5f, "1.5"),
        (-2.25f, "-2.25"),
        (256f, "256"),
        (12345.6789f, "12345.679"),
        (100000000f, "100000000"),
        (12345678.9f, "12345679"),
        (123456789f, "123456790"),
        (999999999f, "1E+09"),
        (1234567890f, "1.234568E+09"),
        (1e15f, "1E+15"),
        (3.4028235e38f, "3.4028235E+38"),
        (1.4e-45f, "1E-45"),
    };

    /// What `ulong.TryParse(token, out _)` answers under the default
    /// `NumberStyles.Integer`, which is the overload the pin calls at 5938.
    private static readonly (string Token, string Answer)[] UnsignedTable =
    {
        ("0", "0"),
        ("123", "123"),
        ("+123", "123"),
        (" 123 ", "123"),
        ("18446744073709551615", "18446744073709551615"),
        ("-1", "false"),
        ("12,345", "false"),
        ("0x10", "false"),
        ("", "false"),
        ("1.0", "false"),
        ("18446744073709551616", "false"),
    };

    private static string Parsed(string token)
    {
        try
        {
            return float.Parse(token, CultureInfo.InvariantCulture)
                .ToString(CultureInfo.InvariantCulture);
        }
        catch (Exception error)
        {
            return "threw " + error.GetType().Name;
        }
    }

    private static string Unsigned(string token)
    {
        return ulong.TryParse(token, out ulong value)
            ? value.ToString(CultureInfo.InvariantCulture)
            : "false";
    }

    private static void Check(string what, string got, string want)
    {
        if (got == want)
        {
            Console.WriteLine($"{what} ok [{got}]");
            return;
        }
        s_failures++;
        Console.WriteLine($"{what} FAIL (got [{got}] table [{want}])");
    }

    private static int Main()
    {
        Console.WriteLine($"runtime {Environment.Version}");
        // The invariant culture's own name is the empty string, so the two
        // separators the tables rest on are named instead: the group one is
        // what makes `1,500` parse, and the decimal one is what makes `.` a
        // point rather than a digit.
        var invariant = CultureInfo.InvariantCulture.NumberFormat;
        Console.WriteLine(
            $"invariant separators decimal [{invariant.NumberDecimalSeparator}] "
            + $"group [{invariant.NumberGroupSeparator}]");

        foreach (var (token, answer) in ParseTable)
        {
            Check($"parse [{token}]", Parsed(token), answer);
        }
        foreach (var (value, printed) in SpellTable)
        {
            Check($"spell {value}", value.ToString(CultureInfo.InvariantCulture), printed);
        }
        foreach (var (token, answer) in UnsignedTable)
        {
            Check($"ulong [{token}]", Unsigned(token), answer);
        }
        Check("spell NaN", float.NaN.ToString(CultureInfo.InvariantCulture), "NaN");
        Check("spell Infinity", float.PositiveInfinity.ToString(CultureInfo.InvariantCulture), "Infinity");
        Check("spell -Infinity", float.NegativeInfinity.ToString(CultureInfo.InvariantCulture), "-Infinity");

        TheBoundaryRule();

        Console.WriteLine(s_failures == 0 ? "all ok" : $"{s_failures} FAIL");
        return s_failures == 0 ? 0 : 1;
    }

    /// The rule `dotnet_single` carries, checked over the whole exponent range
    /// and not only over the two samples: scientific exactly when the decimal
    /// exponent is below -4 or above 8. Each value is built by parsing its own
    /// exponent form, so the exponent under test is the one the runtime reads
    /// back and not a product that could round across a boundary.
    private static void TheBoundaryRule()
    {
        string[] mantissas = { "1", "1.5", "9.9999" };
        int breaches = 0;
        int measured = 0;
        foreach (var mantissa in mantissas)
        {
            for (int exponent = -9; exponent <= 12; exponent++)
            {
                string token = $"{mantissa}E{(exponent < 0 ? "-" : "+")}{Math.Abs(exponent):00}";
                float value = float.Parse(token, CultureInfo.InvariantCulture);
                string printed = value.ToString(CultureInfo.InvariantCulture);
                bool scientific = printed.Contains('E');
                bool expected = exponent < -4 || exponent > 8;
                measured++;
                if (scientific != expected)
                {
                    breaches++;
                    Console.WriteLine(
                        $"boundary [{token}] FAIL (printed [{printed}] scientific {scientific}, rule {expected})");
                }
            }
        }
        if (breaches != 0)
        {
            s_failures += breaches;
            return;
        }
        Console.WriteLine($"boundary ok ({measured} values, scientific below -4 and above 8)");
    }
}