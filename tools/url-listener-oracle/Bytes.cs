// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// How a recorded byte run is written into the fixture.

using System.Globalization;
using System.Text;

namespace Ferroan.UrlListenerOracle;

/// <summary>
/// The recording's byte encoding, and the one place it is written.
///
/// <para>
/// A fixture has to carry raw HTTP — status lines, headers, bodies, and the
/// answers the pin gives to requests that are not HTTP at all — on one line per
/// field, so every byte is written either as itself or as an escape: printable
/// ASCII as itself, <c>\r</c>, <c>\n</c>, <c>\t</c> and <c>\\</c> by name, and
/// every other byte as <c>\x</c> and its two hex digits.
/// </para>
///
/// <para>
/// Four recorded cases carry a run of identical bytes the fixture would
/// otherwise write out byte by byte — the URI path runs at 4,150 and 4,151 that
/// bracket the parser's bound, the 65,536 the VM's ceiling refuses and the
/// 78,905,344 of the at-limit upload — and not one of them is a number the
/// recorder chose. A run of more than 32 identical bytes is therefore written as
/// the byte's escape, the mark <c>×</c> and the count, so the fixture stays the
/// size of the case and not the size of the run. The mark is U+00D7 and
/// <see cref="Escape"/> never produces it: every byte it writes is ASCII, so a
/// mark in the text can only be a mark and the encoding cannot be read two ways.
/// A one-byte change inside a run changes the run's length or its byte, so it
/// changes the text, and the mutation the fixture exists to catch still reddens
/// the run.
/// </para>
/// </summary>
internal static class Bytes
{
    /// <summary>The mark that introduces a run count. ASCII text never holds it.</summary>
    private const char RunMark = '×';

    /// <summary>
    /// A run longer than this many bytes is written as its byte, the mark and its
    /// count; a run of exactly this many is written byte by byte, because
    /// <see cref="Escape"/> takes the run branch on <c>run &gt; RunThreshold</c>
    /// and not on <c>&gt;=</c>. The class summary above states the same rule as
    /// "more than 32", and the two agreed until this line was read against the
    /// comparison it describes.
    /// </summary>
    private const int RunThreshold = 32;

    /// <summary>The bytes as one line of the fixture's text.</summary>
    public static string Escape(byte[] bytes)
    {
        if (bytes is null || bytes.Length == 0)
            return "-";

        // Sized from the input but capped: a recorded run is up to 78,905,344
        // bytes and comes back as one short line, and a builder that
        // pre-allocated for the input would hold seventy-nine million
        // characters to write it. Growth is amortised, so the cap costs nothing
        // but the first few reallocations.
        var text = new StringBuilder(Math.Min(bytes.Length, 256) + 16);
        int i = 0;
        while (i < bytes.Length)
        {
            int run = 1;
            while (i + run < bytes.Length && bytes[i + run] == bytes[i])
                run++;

            if (run > RunThreshold)
            {
                text.Append(One(bytes[i])).Append(RunMark)
                    .Append(run.ToString(CultureInfo.InvariantCulture));
                i += run;
            }
            else
            {
                for (int n = 0; n < run; n++)
                    text.Append(One(bytes[i + n]));

                i += run;
            }
        }

        return text.ToString();
    }

    /// <summary>One byte as the fixture writes it.</summary>
    private static string One(byte b) =>
        b switch
        {
            (byte)'\\' => "\\\\",
            (byte)'\r' => "\\r",
            (byte)'\n' => "\\n",
            (byte)'\t' => "\\t",
            >= 0x20 and < 0x7f => ((char)b).ToString(),
            _ => "\\x" + b.ToString("x2", CultureInfo.InvariantCulture),
        };
}