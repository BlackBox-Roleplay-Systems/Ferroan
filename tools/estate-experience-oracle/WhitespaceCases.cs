// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// The two character sets `dotnet_bool` rests on, recorded from the runtime
// rather than transcribed (Q641, P5.51a). `ExperienceServicesConnector.cs` 83
// calls `bool.Parse`, which trims with `char.IsWhiteSpace` before its
// case-insensitive compare; Ferroan trims with `str::trim`, whose set is the
// Unicode `White_Space` property. The two are equal or the connector diverges
// on a padding character a reply can carry, and the equality had been
// established only by a probe under the ignored `.scratch` — which is not a
// record. That probe's first run was wrong (a `(char)code` cast truncating to
// the low sixteen bits, so every code point above U+FFFF tested its BMP half
// and `0x100009` came back as a tab), and only the shape of its output caught
// it; a committed transcription of a discarded run is exactly the artefact that
// cannot be re-questioned.
//
// This mode enumerates the same question at the pin's runtime and records the
// answer, so the set is rewritten by `cargo xtask experience reply-generate`
// and checked by `reply-verify`, and the region test
// `dotnet_bool_trims_exactly_the_set_the_probe_measured` reads the record
// instead of a hand-listed constant. It starts no server and opens no store:
// the port argument the entry point parses is unused here, and the mode rides
// along on the reply command because both record what the same pinned
// connector's runtime answers.
//
// Two bounds are measured rather than assumed. `char.IsWhiteSpace` takes one
// UTF-16 code unit, so the enumeration runs over the basic multilingual plane
// with the surrogates skipped, and the supplementary planes are counted
// separately: a supplementary `White_Space` character would reach it as a
// surrogate pair and neither surrogate trims, so the bound loses nothing. The
// count of supplementary space separators is recorded and is zero.

using System.Globalization;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json.Nodes;

static class WhitespaceCases
{
    /// <summary>
    /// The characters outside the whitespace set whose padding a reply could
    /// carry and whose answer is not obvious: the four XML 1.0 2.2 forbids that
    /// a first-pass review named, the two near-misses a trim might be tempted
    /// to fold, and NUL — the one character the runtime's own two rules
    /// disagree on, `bool.Parse` ignoring it where `Trim` keeps it.
    /// </summary>
    static readonly int[] Disputed =
    {
        0x0000, 0x001C, 0x001D, 0x001E, 0x001F, 0x200B, 0xFEFF,
    };

    public static int Run(string action, string pin, uint port, string path)
    {
        // The enumeration and its two bounds.
        var whitespace = new List<int>();
        for (int code = 0; code <= 0xFFFF; code++)
        {
            if (code >= 0xD800 && code <= 0xDFFF)
            {
                continue; // a surrogate is not a character and cannot be tested
            }

            if (char.IsWhiteSpace((char)code))
            {
                whitespace.Add(code);
            }
        }

        int supplementary = 0;
        for (int code = 0x10000; code <= 0x10FFFF; code++)
        {
            if (CharUnicodeInfo.GetUnicodeCategory(code) == UnicodeCategory.SpaceSeparator)
            {
                supplementary++;
            }
        }

        // Every measured character through the API the connector calls, so the
        // enumeration cannot be an artefact of the predicate alone: `bool.Parse`
        // padded at the left, at the right and at both ends, what `Trim` keeps,
        // and the ordinal compare the parse documents. An answer is the
        // exception's name when the parse throws.
        var measured = new JsonArray();
        foreach (int code in whitespace.Concat(Disputed))
        {
            char pad = (char)code;
            string padded = pad + "True" + pad;
            measured.Add(new JsonObject
            {
                ["code"] = code.ToString("x4"),
                ["is_whitespace"] = char.IsWhiteSpace(pad),
                ["lead"] = Answer(pad + "True"),
                ["trail"] = Answer("True" + pad),
                ["both"] = Answer(padded),
                ["trim"] = Trimmed(padded),
                ["trim_compare"] = string.Equals(
                    padded.Trim(), "true", StringComparison.OrdinalIgnoreCase).ToString(),
            });
        }

        var document = new JsonObject
        {
            ["pin"] = pin,
            ["mode"] = "experience-whitespace",
            ["runtime"] = RuntimeMajor(),
            ["enumeration"] = new JsonObject
            {
                ["basic_multilingual_plane"] = "U+0000..U+FFFF, surrogates skipped",
                ["supplementary"] = "U+10000..U+10FFFF",
                ["supplementary_space_separators"] = supplementary,
            },
            ["whitespace_count"] = whitespace.Count,
            ["whitespace"] = Codes(whitespace),
            ["disputed"] = Codes(Disputed),
            ["measured"] = measured,
        };
        return Steps.Finish(action, path, "experience-whitespace", document,
            measured.Count, "runtime");
    }

    static JsonArray Codes(IEnumerable<int> codes) =>
        new(codes.Select(code => (JsonNode)code.ToString("x4")).ToArray());

    /// <summary>
    /// The runtime the record names, cut to its major version: ".NET 10" out
    /// of ".NET 10.0.15". The full `FrameworkDescription` carries the patch
    /// release, and the patch release differs between hosts without moving any
    /// measured answer — the whitespace set is a property of the runtime's
    /// Unicode database, and on 11 December 2026 a verify run on the 10.0.14
    /// runtime against the record the 10.0.15 runtime wrote failed on the
    /// runtime field alone, every measured row matching — so comparing the
    /// full string made `reply-verify` fail on every host but the generating
    /// one. The major version is the granularity that still binds: a move
    /// across majors can change the Unicode database the enumeration rests
    /// on, and that failure is the signal to regenerate.
    /// `fixtures/experience/README.md` says so.
    /// </summary>
    static string RuntimeMajor()
    {
        var description = RuntimeInformation.FrameworkDescription;
        int space = description.IndexOf(' ');
        int dot = space < 0 ? -1 : description.IndexOf('.', space + 1);
        return dot < 0 ? description : description[..dot];
    }

    static string Answer(string text)
    {
        try
        {
            return bool.Parse(text) ? "true" : "false";
        }
        catch (Exception error)
        {
            return "THREW " + error.GetType().Name;
        }
    }

    /// <summary>
    /// What `Trim` keeps, one code point per field, so a retained padding
    /// character is visible rather than inferred from the parse's answer.
    /// </summary>
    static string Trimmed(string text)
    {
        var builder = new StringBuilder();
        foreach (char c in text.Trim())
        {
            builder.Append(((int)c).ToString("x4")).Append(' ');
        }
        return builder.ToString();
    }
}