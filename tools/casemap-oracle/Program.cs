// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The case-table probe of Q447's inventory-getters row (P4.G6.1): the
// whole-space scan of .NET's char.ToUpperInvariant that the long-s arm of
// crates/ferroan-scene/src/inventory_order.rs rests on, re-run and compared
// against the table committed here.
//
// Why the row needs it: the pin's InvNameComparer.CompareChars
// (Source/Phlox.ScriptEngine/LSLSystemAPI.cs 5390-5397 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a) reads each character's place
// with
//
//     int val1 = OrderLSL.IndexOf(char.ToUpperInvariant(c1));
//
// over the ASCII-only OrderLSL table at 5388, so a character whose invariant
// upper-case form is ASCII reads a place in the table and one whose upper-case
// form is not reads -1. Ferroan's port answers -1 for every non-ASCII code
// unit, which is the same answer only where the runtime's mapping never
// leaves ASCII; the port's one table place is U+017F (ſ), which the runtime
// maps to 'S' at the table's place 57, and its unit test carries that arm and
// the negatives. The mapping is the .NET runtime's, not the pin's and not a
// package's: char.ToUpperInvariant reads the runtime's invariant table, so
// the measurement belongs to the runtime — SDK 10.0.114 carrying runtime
// .NET 10.0.15 when the table below was recorded — and a runtime move can
// change it. This probe re-runs the scan,
// compares every count, the ASCII mapping and the named characters against
// the committed table, prints a FAIL line naming each difference, and exits
// non-zero on any FAIL, so the arm's constants can be re-derived from a run
// instead of resting on a record.
//
// The measured space is the UTF-16 code unit, because that is the space the
// pin's comparer walks: Compare loops `name1[x]`, a char, so an astral name
// reaches it as its surrogate pair and a lone surrogate is a code unit like
// any other. The scan below covers every non-ASCII code unit (0x80..0xFFFF)
// and counts the surrogates separately. The row's first scratch probe walked
// code points with `(char)cp` instead, and an explicit int-to-char conversion
// truncates: every code point of the sixteen supplementary planes was measured
// as its low code unit, so 'ſ' was counted seventeen times and the counts
// below are seventeenths of the scratch run's. docs/found/Q447.md carries the
// correction.
//
//   dotnet run --project tools/casemap-oracle
//
// The build needs no package. The header line names the runtime the answers
// came from; the program prints one line per section — `ok` or `FAIL` against
// the committed table — then a summary, and exits non-zero on any FAIL.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Runtime.InteropServices;

static class CasemapOracle
{
    /// The pin's table, transcribed from LSLSystemAPI.cs 5388 at Pin10 and
    /// read back against it: the printable ASCII range in the pin's own order.
    const string OrderLSL = " !\"#$%&'()*+,-./0123456789:;<=>?@[\\]^_`ABCDEFGHIJKLMNOPQRSTUVWXYZ{|}~";

    // ── The committed table, measured at SDK 10.0.114 / runtime .NET 10.0.15
    //    on 2026-12-17 ────

    /// Every non-ASCII code unit the scan covers: 0x80..0xFFFF.
    const int ExpectMeasured = 65_408;
    /// Code units whose invariant upper-case form is themselves, surrogates apart.
    const int ExpectUnchanged = 62_189;
    /// The 2,048 surrogate code units, each mapping to itself (place -1).
    const int ExpectSurrogatesUnchanged = 2_048;
    /// Code units mapped to a non-ASCII upper-case form (place -1).
    const int ExpectNonAsciiMapping = 1_170;
    /// Code units mapped into ASCII: exactly one, U+017F, to 'S' at place 57.
    const int ExpectAsciiMapping = 1;
    const int ExpectAsciiCodePoint = 0x017F;
    const char ExpectAsciiUpper = 'S';
    const int ExpectAsciiPlace = 57;

    /// The five characters the row's reading and the reviews named, each with
    /// the upper-case form and the table place the measurement gave.
    static readonly (int Cp, char Upper, int Place)[] Named =
    {
        (0x00DF, 'ß', -1), // ß LATIN SMALL LETTER SHARP S maps to itself
        (0x0131, 'ı', -1), // ı LATIN SMALL LETTER DOTLESS I maps to itself
        (0x017F, 'S', 57),      // ſ LATIN SMALL LETTER LONG S maps to 'S'
        (0x212A, 'K', -1), // K KELVIN SIGN maps to itself
        (0x00E9, 'É', -1), // é maps to É, non-ASCII, place -1
    };

    static int Main()
    {
        Console.WriteLine(string.Format(
            CultureInfo.InvariantCulture,
            "casemap-oracle: Q447's case-table scan of char.ToUpperInvariant over the UTF-16 code units on {0}",
            RuntimeInformation.FrameworkDescription));

        // The table's own shape, so a mistyped transcription cannot pass.
        int fails = Check("table length", 69, OrderLSL.Length);
        fails += Check("table place of 'S'", 57, OrderLSL.IndexOf('S'));

        int measured = 0;
        int unchanged = 0;
        int surrogatesUnchanged = 0;
        int nonAsciiMapping = 0;
        var ascii = new List<int>();
        for (int cu = 0x80; cu <= 0xFFFF; cu++)
        {
            measured++;
            char c = (char)cu;
            char upper = char.ToUpperInvariant(c);
            if (upper == c)
            {
                if (c >= 0xD800 && c <= 0xDFFF)
                {
                    surrogatesUnchanged++;
                }
                else
                {
                    unchanged++;
                }
            }
            else if (upper < 128)
            {
                ascii.Add(cu);
            }
            else
            {
                nonAsciiMapping++;
            }
        }

        fails += Check("measured code units", ExpectMeasured, measured);
        fails += Check("unchanged", ExpectUnchanged, unchanged);
        fails += Check("surrogates unchanged", ExpectSurrogatesUnchanged, surrogatesUnchanged);
        fails += Check("non-ASCII mapping", ExpectNonAsciiMapping, nonAsciiMapping);
        fails += Check("ASCII mapping", ExpectAsciiMapping, ascii.Count);

        foreach (int cu in ascii)
        {
            char upper = char.ToUpperInvariant((char)cu);
            int place = OrderLSL.IndexOf(upper);
            bool ok = cu == ExpectAsciiCodePoint && upper == ExpectAsciiUpper && place == ExpectAsciiPlace;
            Console.WriteLine(string.Format(
                CultureInfo.InvariantCulture,
                "  U+{0:X4} '{1}' -> '{2}' (U+{3:X4}) place {4} {5}",
                cu, (char)cu, upper, (int)upper, place,
                ok ? "ok" : $"FAIL (table U+{ExpectAsciiCodePoint:X4} -> 'S' place {ExpectAsciiPlace})"));
            if (!ok)
            {
                fails++;
            }
        }

        foreach ((int cp, char upper, int place) in Named)
        {
            char c = (char)cp;
            char gotUpper = char.ToUpperInvariant(c);
            int gotPlace = OrderLSL.IndexOf(gotUpper);
            bool ok = gotUpper == upper && gotPlace == place;
            Console.WriteLine(string.Format(
                CultureInfo.InvariantCulture,
                "  U+{0:X4} '{1}' -> U+{2:X4} '{3}' place {4} {5}",
                cp, c, (int)gotUpper, gotUpper, gotPlace,
                ok ? "ok" : $"FAIL (table U+{(int)upper:X4} place {place})"));
            if (!ok)
            {
                fails++;
            }
        }

        Console.WriteLine(fails == 0
            ? "casemap-oracle: all ok"
            : $"casemap-oracle: {fails} FAIL");
        return fails == 0 ? 0 : 1;
    }

    static int Check(string what, int expect, int got)
    {
        bool ok = expect == got;
        Console.WriteLine($"  {what}: {got.ToString(CultureInfo.InvariantCulture)} " +
                          (ok ? "ok" : $"FAIL (table {expect.ToString(CultureInfo.InvariantCulture)})"));
        return ok ? 0 : 1;
    }
}