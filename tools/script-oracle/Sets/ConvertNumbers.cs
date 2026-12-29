// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// convert-numbers.txt: Q877's recording — the two `Convert` string conversions a
// script's setter list element meets, over the table the row names, and the
// row's own case through a running script.
//
// The pin's site is `LSLSystemAPI.cs` 8410, `(float)Convert.ToDouble(data[idx++])`
// for `PRIM_TYPE`'s first shape case — the `primTypeCode` 8398 reads — with the
// same conversion at 8422, 8435, 8447 and 8460 for the other shape cases and at
// 8466-8468 for cases 4-6's revolutions, radius offset and skew, and the clamp
// behind all of them at 8814-8815
// (`Math.Max(0f, Math.Min(0.99f, hollow))` into `ProfileHollow`). `Convert.ToDouble`
// and `Convert.ToSingle` are the two widths a string can take; en-US is the
// culture `Program.Main` installs as `ServerCulture` before any set runs, and
// the two symbols the word arms answer are that culture's own: NaN, the infinity
// symbol U+221E and its negative.
//
// Three sections. `double` and `single` answer the one case list, in the one
// order, and a case line reads
//
//     case <text> OK <bits>
//     case <text> ERR <Type> <message>
//
// `<text>` and `<message>` are escaped the one way: every UTF-16 code unit
// below U+0020 or above U+007E is `\` plus four lowercase hex digits, or `\u`
// plus four above U+007E, and every other code unit rides raw. U+0020 is
// neither bound, so the space rides raw in both fields — the space white's rows
// and several grammar rows carry one in `<text>`, and a message carries its own
// spaces — so a row splits on the first ` OK ` or ` ERR ` keyword and not on
// single spaces, and the message's rest is the last field. `<bits>` is the answer's own bits in lowercase hex —
// sixteen digits for the double and eight for the float — which is how the NaN
// the runtime answers (0xfff8000000000000 and 0xffc00000, the sign bit set,
// unlike Rust's f64::NAN) is told from a quiet zero and from the other
// infinity, and how an overflow to infinity is told from a large finite number.
//
// The case list is the row's. Every one of the thirty-three borders — the
// twenty-five code points `char.IsWhiteSpace` takes, the six ASCII and the
// nineteen beyond them, U+0085, U+00A0, U+1680, U+2000 through U+200A,
// U+2028, U+2029, U+202F, U+205F and U+3000, and the eight that look like
// white and are not, U+001C through U+001F, U+00AD, U+180E, U+200B and
// U+202E, which no white rule takes — is put in the fifteen shapes: before a
// digit, after one and on each side of one, before and after NaN, before and
// after the infinity symbol and before and after the word Infinity, with the
// sign of NaN and of each of the two signed infinities, and beside 1e3 and
// beside 1,000. The twenty-five whites alone then carry the thirteen edge
// shapes: a sign under a white, a white between a sign and a symbol, a white
// inside a word, a text of nothing but whites, two whites at one end, and the
// five places a NUL meets a white. Then the grammar's own edges — the
// exponents and their signs, the group separators and their misplacements, the
// overflow to infinity and the underflow to zero, the signed zero, the
// prefixes and suffixes a radix or a type character would wear, the
// full-width and Arabic-Indic digits, and the inner whites and NULs.
//
// The third section is the row's case end to end: `llUnescapeURL` builds
// U+202F before the en-US infinity symbol (`Uri.UnescapeDataString`, 16026,
// decodes it as UTF-8), case 0's hollow carries it, the clamp at 8814 takes it
// to 0.99 and the part's `ProfileHollow` answers 49500, read back before the
// run and after it, beside the script's two says. The script is the
// carry-hollow shape Q502 recorded (PRIM_TYPE 9, the pin's `primTypeCode` 0, a
// zero hole shape, the cut, the hollow, and the three zero vectors), so the
// only difference from that section is the hollow's own text.
//
// The recording carries no `platform` and no `arithmetic` line and no `clock`
// line: a `Convert` answer is the runtime's own and not the host's, the NaN's
// sign bit included, so every host must answer the same file.
//
// convert-numbers-hollow.lsl is the script the third section runs. The Rust
// compare in crates/ferroan-scripting/tests/convert_numbers.rs reads the two
// width sections, and crates/ferroan-scene/src/frame/tests/
// convert_numbers_replay.rs runs the script on the Ferroan frame and reads the
// shape the same way.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ConvertNumbersSet : RecordingSet
    {
        public override string Name => "convert-numbers";

        public override string Record(string revision, bool yengine) => RunConvertNumbers(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("convert-numbers-hollow.lsl", ConvertNumbersHollowScript) };
    }

    // ── The conversion table (Q877) ───────────────────────────────────────────

    // Every constant carries a `ConvertNumbers` prefix because every set is one
    // partial class: an unprefixed name collides with another set's. The whites
    // and the symbols are spelled as escapes and not as the characters they
    // name, because four of them are invisible or are themselves a line break.

    /// <summary>
    /// The twenty-five code points .NET's number parser takes as surrounding
    /// white under en-US: the six ASCII and the nineteen beyond them. The order
    /// is the table's, ASCII first and then the code points, so the recording's
    /// lines read in it.
    /// </summary>
    private static readonly string[] ConvertNumbersWhites =
    {
        "\t", "\n", "\v", "\f", "\r", " ",
        "\u0085", "\u00A0", "\u1680",
        "\u2000", "\u2001", "\u2002", "\u2003", "\u2004", "\u2005", "\u2006",
        "\u2007", "\u2008", "\u2009", "\u200A",
        "\u2028", "\u2029", "\u202F", "\u205F", "\u3000",
    };

    /// <summary>
    /// The code points that look like white and are not: the four C0 information
    /// separators, the soft hyphen, the Mongolian vowel separator, the zero-width
    /// space and the right-to-left override. Each of them before and after a
    /// digit, a word and an infinity symbol answers the `FormatException`.
    /// </summary>
    private static readonly int[] ConvertNumbersNearMisses =
    {
        0x001C, 0x001D, 0x001E, 0x001F, 0x00AD, 0x180E, 0x200B, 0x202E,
    };

    /// <summary>The infinity symbol the en-US culture names, U+221E.</summary>
    private const string ConvertNumbersInfinity = "\u221E";

    /// <summary>The fifteen shapes every white and every near miss is put in.</summary>
    private static readonly Func<string, string>[] ConvertNumbersShapes =
    {
        w => w + "5",
        w => "5" + w,
        w => w + "5" + w,
        w => w + "NaN",
        w => "NaN" + w,
        w => w + "-NaN",
        w => w + "+NaN",
        w => w + ConvertNumbersInfinity,
        w => ConvertNumbersInfinity + w,
        w => w + "-" + ConvertNumbersInfinity,
        w => "+" + ConvertNumbersInfinity + w,
        w => w + "Infinity",
        w => "Infinity" + w,
        w => w + "1e3",
        w => w + "1,000",
    };

    /// <summary>
    /// The thirteen edges of the boundary: a sign under a white, a white between
    /// a sign and a symbol, a white inside a word, a text of nothing but whites,
    /// two whites at one end, and the five places a NUL meets a white.
    /// </summary>
    private static readonly Func<string, string>[] ConvertNumbersEdgeShapes =
    {
        w => w + "-5",
        w => w + "+5",
        w => "+" + w + ConvertNumbersInfinity,
        w => "-" + w + ConvertNumbersInfinity,
        w => w + "NaN" + w,
        w => "N" + w + "aN",
        w => w,
        w => w + w + "5",
        w => "5" + w + "\0",
        w => "\0" + w + "5",
        w => "\0" + w + "NaN",
        w => w + "5\0",
        w => "5\0" + w,
    };

    /// <summary>
    /// The grammar's own rows, with no white to read: the words and their case,
    /// the exponents and their signs, the group separators and their
    /// misplacements, the overflow and the underflow, the signed zero, the
    /// prefixes and suffixes a radix or a type character would wear, and the
    /// inner whites and NULs.
    /// </summary>
    private static readonly string[] ConvertNumbersGrammar =
    {
        "", "5", " 5 ", "+5", "-5", "5.", ".5", "0.0", "-0",
        "1e3", "1E3", "1e+3", "1e-3", "1.5e10", "1e23",
        "1e", "e5", ".e5", "5e", "0x1p3", "0x10", "1_000", "0b1", "1d", "1f",
        "1,000", "1,000,000", "1,000,000,000", "1,00", "1,000.", "1,000.5",
        ",100", "1,", "1,0000", "1,,000", "1,23,456", "12,34,567",
        "1 2", "12 a", "12.7 a",
        "NaN", "nan", "NAN", "nAn", " nan", "NAN ", "+NaN", "-NaN",
        "NaN\0", "\0NaN", "NaN \0", "\tNaN\0",
        ConvertNumbersInfinity,
        "-" + ConvertNumbersInfinity,
        "+" + ConvertNumbersInfinity,
        ConvertNumbersInfinity + "\0",
        "-" + ConvertNumbersInfinity + "\0",
        ConvertNumbersInfinity + " ",
        " " + ConvertNumbersInfinity,
        ConvertNumbersInfinity + "5",
        "5" + ConvertNumbersInfinity,
        "Infinity", "-Infinity", "+Infinity", "Infinity\0",
        "99999999999999999999", "12345678901234567890", "1e308", "1e309",
        "-1e309", "1e-999", "1e-320", "3.5e39", "1e-46",
        "--5", "++5", "+-5", "1..2",
        "\uFF15", "\u0661\u0662",
        " \tNaN", " \t5", "- " + ConvertNumbersInfinity, "+ NaN",
        " NaN\0", " 5\0", "5 \0", "5\0 ", "\0 ", " \0",
    };

    /// <summary>
    /// Every case, in the order the recording carries them: every white and
    /// every near miss in every shape and every edge shape, then the grammar's
    /// rows. Duplicates drop, so a shape a white answers twice carries once.
    /// </summary>
    private static readonly string[] ConvertNumbersCases = BuildConvertNumbersCases();

    private static string[] BuildConvertNumbersCases()
    {
        var cases = new List<string>();
        var borders = ConvertNumbersWhites
            .Concat(ConvertNumbersNearMisses.Select(cp => char.ConvertFromUtf32(cp)));
        foreach (var border in borders)
        {
            foreach (var shape in ConvertNumbersShapes)
            {
                cases.Add(shape(border));
            }
        }
        foreach (var white in ConvertNumbersWhites)
        {
            foreach (var shape in ConvertNumbersEdgeShapes)
            {
                cases.Add(shape(white));
            }
        }
        cases.AddRange(ConvertNumbersGrammar);
        return cases.Distinct().ToArray();
    }

    /// <summary>
    /// The escape both fields ride: a code unit below U+0020 spelled `\` plus
    /// four lowercase hex digits, one above U+007E spelled `\u` plus four, and
    /// every other code unit raw. The Rust compare spells the same
    /// rule, so a message's own text — which carries the case's NULs and whites
    /// through — compares byte for byte.
    /// </summary>
    private static string ConvertNumbersShow(string text)
    {
        var sb = new StringBuilder(text.Length);
        foreach (var c in text)
        {
            if (c < 0x20 || c > 0x7E)
            {
                sb.Append(c > 0x7E ? "\\u" : "\\").Append(((int)c).ToString("x4"));
            }
            else
            {
                sb.Append(c);
            }
        }
        return sb.ToString();
    }

    private static string ConvertNumbersDoublePayload(string text) =>
        ConvertNumbersAnswer(() => Convert.ToDouble(text), v => BitConverter.DoubleToInt64Bits(v).ToString("x16"));

    private static string ConvertNumbersSinglePayload(string text) =>
        ConvertNumbersAnswer(() => Convert.ToSingle(text), v => BitConverter.SingleToInt32Bits(v).ToString("x8"));

    /// <summary>
    /// One conversion's answer as a case's payload: `OK` and the bits, or `ERR`,
    /// the exception's type name and its message escaped. Every row the table
    /// throws answers `FormatException` with `The input string '<text>' was not
    /// in a correct format.`; an overflow is not an exception, it answers the
    /// infinity, so no row carries an `OverflowException`.
    /// </summary>
    private static string ConvertNumbersAnswer<T>(Func<T> call, Func<T, string> bits)
    {
        try
        {
            return "OK " + bits(call());
        }
        catch (Exception ex)
        {
            return "ERR " + ex.GetType().Name + " " + ConvertNumbersShow(ex.Message ?? string.Empty);
        }
    }

    private static void AppendConvertNumbersWidth(StringBuilder sb, string section, Func<string, string> payload)
    {
        Line(sb, "section " + section);
        foreach (var text in ConvertNumbersCases)
        {
            Line(sb, "case " + ConvertNumbersShow(text) + " " + payload(text));
        }
    }

    private static string RunConvertNumbers(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        AppendConvertNumbersWidth(sb, "double", ConvertNumbersDoublePayload);
        AppendConvertNumbersWidth(sb, "single", ConvertNumbersSinglePayload);
        WriteConvertNumbersScript(sb, yengine);
        return sb.ToString();
    }

    // ── The row's case through a running script (Q877) ────────────────────────

    /// <summary>
    /// The script the third section runs: the carry-hollow shape Q502 recorded,
    /// with case 0's hollow a narrow no-break space (U+202F) before the en-US
    /// infinity symbol. `llUnescapeURL` is how a script builds a character the
    /// source cannot spell, and `Uri.UnescapeDataString` (16026) decodes the
    /// escapes as UTF-8, so the element the hollow reads is the two code points
    /// and not six characters.
    /// </summary>
    private const string ConvertNumbersHollowScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        llSetPrimitiveParams([9, 0, 0, <0.5,0.5,0.5>, llUnescapeURL(\"%E2%80%AF%E2%88%9E\"), <0.0,0.0,0.0>, <0.0,0.0,0.0>, <0.0,0.0,0.0>]);\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    /// <summary>
    /// The script's own asset and item keys. The bytecode cache is a file keyed
    /// on the asset id under a folder every harness of this assembly shares, so
    /// no other set's key may reach this script's source; the prefix is this
    /// set's alone.
    /// </summary>
    private static readonly UUID ConvertNumbersAsset = new("50877000-0000-4000-8000-0000000000a1");

    private static readonly UUID ConvertNumbersItem = new("50877000-0000-4000-8000-0000000000a2");

    private static readonly TimeSpan ConvertNumbersCap = TimeSpan.FromSeconds(300);

    /// <summary>
    /// The third section: the script rezzed in the harness's own prim, pumped
    /// until it has said both of its lines and waits, and then the hollow the
    /// clamp left stored, read before the run and after it so the pair witnesses
    /// the write and not a value the box shape already held. A run that answers
    /// anything else fails here rather than recording a half section: the script
    /// dead, the says not two, or a shout on the debug channel, which is what
    /// `TerminateWithError` leaves.
    /// </summary>
    private static void WriteConvertNumbersScript(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        // The hollow as the box shape carries it before the script runs, so the
        // read-back after it is a write and not a value the shape already held.
        ushort before = h.Prim.Shape.ProfileHollow;
        UUID item = h.RezScript(ConvertNumbersHollowScript, ConvertNumbersAsset, ConvertNumbersItem);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= 2 && h.RunStateOf(item) == "Waiting",
                ConvertNumbersCap))
        {
            throw new InvalidOperationException(
                "the script-hollow script did not settle: "
                + h.Diagnose(item) + h.StatusOf(item) + DiagnoseLoader(h.Loader, item));
        }
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
        {
            throw new InvalidOperationException("the script-hollow script is " + h.RunStateOf(item));
        }
        int said = h.SaidOn.Count(s => s.Channel == 0);
        int debug = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (said != 2 || debug != 0)
        {
            throw new InvalidOperationException(
                $"the script-hollow run said {said} and shouted {debug}, not two and none");
        }
        Line(sb, "section script-hollow");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ConvertNumbersHollowScript))));
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel != 0)
            {
                throw new InvalidOperationException("the script-hollow script said on channel " + channel);
            }
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "hollow-profile before " + before);
        Line(sb, "hollow-profile after " + h.Prim.Shape.ProfileHollow);
    }
}