// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The `Vector3d.TryParse` grammar `UserProfileModule` reads a pick's `GlobalPos`
// column with, in the three arrays `Run` assembles: the culture the library
// forces before it parses anything (`culture`), what `double.TryParse` makes of
// each word and literal a component can be (`doubles`), and what the whole scan
// makes of each text (`rows`). OpenMetaverse is a NuGet assembly with no source
// in the pin, so — as `scalars` and `members` already record — this is the only
// way to read that behaviour other than by running it. stdout is one JSON
// object.
//
// `UserProfileModule.cs` parses the column four times at Pin10
// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: 1040 and 1068 inside
// `PickInfoRequest`, which is the door Q860 ports, and 1157 inside `GetPick` and
// 1334 inside a write path this part does not reach. All four call the same
// `Vector3d.TryParse`, so the grammar is one measurement however many callers
// have it, and `crates/ferroan-region/src/global_pos.rs` is matched against this
// fixture row by row.
//
// Every value is a literal in this file, so the run is deterministic and needs
// no database, no server and no stdin. A component is recorded by its IEEE-754
// bits rather than by a decimal text, the way `scalars` records a Real: `NaN`,
// the two infinities and `-0.0` have no JSON number that round trips to them,
// and the bits are what the Rust side rebuilds the value from. Each row carries
// `units`, the UTF-16 code-unit count the pin's scan and its five length guards
// are arithmetic on, beside `runes`, the count a character-counting port would
// use, so a row where the two differ is visible in the fixture rather than
// inferred.

using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using OpenMetaverse;

static class GlobalPosCases
{
    /// The texts the scan is asked about: the seven-unit shortest form, the
    /// shapes the five length guards separate, the ones a split into three parts
    /// would answer differently from the pin's scan, the number grammars
    /// en-US decides, and the astral pair that makes `units` and `runes` differ.
    /// Each row's answer is the pin's, not a trace of it.
    static readonly string[] Rows =
    {
        // The accepted forms, and the six-unit boundary of the first guard.
        "<0,0,0>",
        "<4,5,6>",
        "<1,2,3>",
        "<256.5,257.25,-258>",
        "<1e3,2E-1,3.5>",
        "<1,000,0>",
        "<+1,-2,+3>",
        "<.5,.5,.5>",
        "<5.,5,5>",
        "<000,000,000>",
        "<0.0000000001,0,0>",
        "<1.7976931348623157e308,0,0>",
        // White the pin trims, inside and outside the brackets.
        "< 1 , 2 , 3 >",
        "<\t1,\t2,\t3>",
        "<1,2,3> ",
        " <1,2,3>",
        "<1,2,3> > ",
        // Text around the brackets, which only the first `<` and the first `>`
        // after the second comma are looked for.
        "<1,2,3>extra",
        "extra<1,2,3>",
        "x<1,2,3>y<4,5,6>z",
        "<1,2,3>><4,5,6>",
        "<1,2,3>,<4,5,6>",
        // The words and the exponent overflow en-US decides.
        "<NaN,0,0>",
        "<nan,0,0>",
        "<+NaN,0,0>",
        "<-NaN,0,0>",
        "<1e400,0,0>",
        "<-1e400,0,0>",
        // A negative zero and a subnormal, both of which go into the (184)'s
        // `PosGlobal` with a sign bit and an exponent a decimal text hides.
        "<-0,-0,-0>",
        "<1e-324,0,0>",
        "<infinity,0,0>",
        "<Infinity,0,0>",
        "<INFINITY,0,0>",
        "<iNfInItY,0,0>",
        "<inf,0,0>",
        "<INf,0,0>",
        "<+Infinity,0,0>",
        "<-inf,0,0>",
        "<  Infinity ,0,0>",
        // Shorter than the first guard's seven units.
        "",
        " ",
        "0,0,0",
        "<0,0>",
        "<1,2,>",
        "<,1,2>",
        "<1,,>",
        "<1,2,3",
        "1,2,3>",
        "<>",
        "< >",
        "<,,>",
        "<,>",
        "<.>",
        "<-.>",
        // No `<` at all, which leaves the scan's index at the end of the text.
        "[0,0,0]",
        "null",
        "abc",
        // A separator the scan does not look for, so its index runs off the end.
        "<1;2;3>",
        "<1|2|3>",
        "<1 2 3>",
        "< , , >",
        "<+,-,+>",
        // A component that is not a number.
        "<a,b,c>",
        "<.e5,0,0>",
        "<1.2.3,0,0>",
        "<1e,0,0>",
        "<--1,0,0>",
        "<1d,0,0>",
        "<1f,0,0>",
        "<1F,0,0>",
        "<1m,0,0>",
        "<0x10,0,0>",
        "<0x1p3,0,0>",
        "<1_000,0,0>",
        "<1,2,3 ",
        // The first guard is arithmetic on UTF-16 units, so a nested bracket
        // moves the first component's span.
        "<<<1,2,3>>>",
        // A component that is a number, and a third that is not.
        "<0,0,0,0>",
        "<1,2,3,4,5>",
        // An astral pair before the `<`: nine units and eight runes, and the
        // pair inside a component, which no double parser on either side reads.
        "\U0001F600<1,2,3>",
        "<\U0001F600,1,2>",
    };

    /// The words and literals a component can be, which is the grammar the scan
    /// hands each component to. `Infinity` in every case and sign is the one the
    /// invariant culture takes and en-US refuses, so it is here rather than left
    /// to the rows.
    static readonly string[] Doubles =
    {
        " 1 ",
        "\t1\t",
        "+1",
        "-1",
        ".5",
        "5.",
        "000",
        "1.0e5",
        "1e3",
        "1E-1",
        "1e-3",
        "0.0000000001",
        "1.7976931348623157e308",
        "1e400",
        "-1e400",
        "NaN",
        "nan",
        "NAN",
        "+NaN",
        "-NaN",
        "Infinity",
        "infinity",
        "INFINITY",
        "iNfInItY",
        "inf",
        "INF",
        "+inf",
        "-inf",
        "+Infinity",
        "-Infinity",
        "Infinity ",
        "  Infinity",
        "1d",
        "1D",
        "1f",
        "1F",
        "1m",
        "0x10",
        "0x1p3",
        "1_0",
        "1,000",
        "1e",
        "-",
        "+",
        ".",
        "e5",
        "1.2.3",
        "",
        "١",
        "１",
        " 1",
    };

    public static int Run()
    {
        var culture = new JsonObject
        {
            ["name"] = Utils.EnUsCulture.Name,
            ["display_name"] = Utils.EnUsCulture.DisplayName,
            ["native_name"] = Utils.EnUsCulture.NativeName,
            ["decimal_separator"] = Utils.EnUsCulture.NumberFormat.NumberDecimalSeparator,
            ["group_separator"] = Utils.EnUsCulture.NumberFormat.NumberGroupSeparator,
            ["positive_sign"] = Utils.EnUsCulture.NumberFormat.PositiveSign,
            ["negative_sign"] = Utils.EnUsCulture.NumberFormat.NegativeSign,
            // The two styles the scan passes, recorded because the refusal of
            // `Infinity` below is a property of this pair and not of .NET.
            ["float_style"] = NumberStyles.Float.ToString(),
            ["allow_hex"] = (NumberStyles.Float & NumberStyles.AllowHexSpecifier) != 0,
            ["allow_thousands"] = (NumberStyles.Float & NumberStyles.AllowThousands) != 0,
        };

        var json = new JsonObject
        {
            ["culture"] = culture,
            ["doubles"] = DoubleRows(),
            ["rows"] = RowRows(),
        };
        Console.WriteLine(json.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
        return 0;
    }

    /// What `double.TryParse(text, NumberStyles.Float, Utils.EnUsCulture)` makes
    /// of each word, with the bits of the value it produced when it did.
    static JsonArray DoubleRows()
    {
        var rows = new JsonArray();
        foreach (string text in Doubles)
        {
            bool ok = double.TryParse(text, NumberStyles.Float, Utils.EnUsCulture, out double value);
            rows.Add(DoubleRow(text, ok, value));
        }
        return rows;
    }

    /// What `Vector3d.TryParse(text, out Vector3d)` makes of each text, with the
    /// three components' bits and the two counts the scan's guards are read
    /// against. A refusal carries no bits, the shape `scalars` gives a throw.
    static JsonArray RowRows()
    {
        var rows = new JsonArray();
        foreach (string text in Rows)
        {
            bool ok = Vector3d.TryParse(text, out Vector3d value);
            var row = new JsonObject
            {
                ["text"] = text,
                ["units"] = text.Length,
                ["runes"] = CountRunes(text),
                ["ok"] = ok,
            };
            if (ok)
            {
                row["x"] = Bits(value.X);
                row["y"] = Bits(value.Y);
                row["z"] = Bits(value.Z);
            }
            rows.Add(row);
        }
        return rows;
    }

    static JsonObject DoubleRow(string text, bool ok, double value)
    {
        var row = new JsonObject
        {
            ["text"] = text,
            ["ok"] = ok,
        };
        if (ok)
            row["bits"] = Bits(value);
        return row;
    }

    /// The IEEE-754 bits as sixteen hex digits, the record `scalars` uses for a
    /// Real, because `NaN`, both infinities and `-0.0` have no JSON number.
    static string Bits(double value) => BitConverter.DoubleToInt64Bits(value).ToString("x16");

    /// The code points in the text, which is what a port that counts characters
    /// rather than UTF-16 units would compare against `text.Length`.
    static int CountRunes(string text)
    {
        int count = 0;
        foreach (var _ in text.EnumerateRunes())
            count++;
        return count;
    }
}