// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// stringcodec.txt: P4.F1.14's iwStringCodec recording (Q349). Forty-four cases,
// each one call made directly on a loaded, idle script's own API object from
// this thread, as the script thread calls it, with the engine clock frozen so
// the sleep a call sets reads exactly as `NextWakeup - now`, and the chat
// throttle on, so an error's shout takes its 15 ms and, a later sleep replacing
// an earlier one, replaces any length sleep before it.
//
// How the lines read: `pin` and `engine` name the revision and the engine; each
// case opens with `case N <name>` and its call as `case N in codec <hex> op <0
// decode | 1 encode | 2 validate> input <hex or "gen ascii N"> params <count>`
// with every parameter appended as ` <hex>` or ` int <decimal>`; then the
// answer — `case N ret <hex>` of the result's raw UTF-16 code units, or
// `case N retlen` and `case N retsha` when it is longer than 400 units — or,
// when the call threw, `case N exc <type> <hex of the message>`; then every
// `case N err <hex>` DEBUG_CHANNEL shout in order; then `case N sleep <ms>`,
// the effective sleep. All string payloads are the hex of the string's raw
// UTF-16 code units, little-endian, which keeps a lone surrogate an input or a
// result carries instead of replacing it the way `Encoding.Unicode.GetBytes`
// does.
//
// The Rust walk in `crates/ferroan-scripting/src/halcyon.rs`
// (`the_codec_cases_match_the_phlox_recording`) replays every case and compares
// each field above against the port; the inputs and the throws that leave the
// call are the pin's own golden vectors where one matches. The five bound ids
// the call is refused under are in `docs/limits/script.codec-*.md`.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class StringCodecSet : RecordingSet
    {
        public override string Name => "stringcodec";

        public override string Record(string revision, bool yengine) =>
            RunStringCodec(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            Array.Empty<(string, string)>();
    }


    // ── P4.F1.14: iwStringCodec ─────────────────────────────────────────────────

    /// <summary>
    /// One recorded <c>iwStringCodec</c> call. <see cref="GenKind"/> is set for a generated input
    /// (the length sleeps need a long string the recording does not spell out); otherwise
    /// <see cref="Input"/> is the literal string. <see cref="Params"/> is the <c>extraParams</c>
    /// list, empty for every case but the two input-codec ones.
    /// </summary>
    private readonly record struct CodecCase(
        int N,
        string Name,
        string Codec,
        int Op,
        string Input,
        string GenKind,
        int GenN,
        object[] Params);

    /// <summary>
    /// The cases the row names (docs/plans/PHASE4-FUNCTIONS-PURE.md, P4.F1.14's Oracle), each a
    /// behavior the recording must tell apart: the six alphabets in both directions and validate,
    /// the caught <c>ascii</c> decode error, the empty codec, an unknown codec, the length sleeps and
    /// a length sleep a shout replaces, and the input-codec path including the null it leaves. The
    /// uuid validate cases also pin the permissive group prefixes the pin's golden vectors record
    /// (<c>0x</c> and <c>+</c> accepted inside a fixed-width group, <c>-</c> and a 32-character
    /// <c>0X</c> refused), the 32-hex uuid decode the <c>pad_dashes</c> slice throws on, the base64
    /// whitespace skip with its odd trailing byte, and a lone lower surrogate's substitution. The
    /// inputs and the throws that leave the call are the pin's own golden vectors where one matches.
    /// Cases 42-44 record the three Framework message texts the first forty-one cases left
    /// uncompare: <c>Convert.ToByte</c>'s hex-digit-then-junk throw, the escape routine's 65,520-unit
    /// length limit and its run-ending-in-a-lone-high-surrogate refusal, so every message the codec
    /// throws out is compared against the engine rather than only the six the first cases reached.
    /// </summary>
    private static readonly CodecCase[] CodecCases =
    {
        new(1, "b16-encode", "base16", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(2, "b16-decode", "base16", 0, "480065006c006c006f002c00200057006f0072006c0064002100", null, 0, Array.Empty<object>()),
        new(3, "b16-validate-pass", "base16", 2, "6100", null, 0, Array.Empty<object>()),
        new(4, "b16-validate-fail", "base16", 2, "abcdef", null, 0, Array.Empty<object>()),
        new(5, "b16-decode-no-digits", "base16", 0, "zz", null, 0, Array.Empty<object>()),
        new(6, "b64-encode", "base64", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(7, "b64-decode", "base64", 0, "SABlAGwAbABvACwAIABXAG8AcgBsAGQAIQA=", null, 0, Array.Empty<object>()),
        new(8, "b64-validate-pass", "base64", 2, "SABlAGwAbABvACwAIABXAG8AcgBsAGQAIQA=", null, 0, Array.Empty<object>()),
        new(9, "b64-validate-fail", "base64", 2, "!!", null, 0, Array.Empty<object>()),
        new(10, "b64safe-encode", "base64-safe", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(11, "b64safe-decode", "base64-safe", 0, "SABlAGwAbABvACwAIABXAG8AcgBsAGQAIQA=", null, 0, Array.Empty<object>()),
        new(12, "b4k-encode", "base4096", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(13, "b4k-validate", "base4k", 2, "Hello", null, 0, Array.Empty<object>()),
        new(14, "b4k-decode-length-negative", "base4096", 0, "=", null, 0, Array.Empty<object>()),
        new(15, "uuid-encode", "uuid", 1, "ABCDEFGH", null, 0, Array.Empty<object>()),
        new(16, "uuid-validate-pass", "uuid", 2, "0F8B4C9A-1234-5678-9ABC-DEF012345678", null, 0, Array.Empty<object>()),
        new(17, "uuid-validate-fail", "uuid", 2, "(00000000-0000-0000-0000-000000000000)", null, 0, Array.Empty<object>()),
        new(18, "uuid-decode-minus", "uuid", 0, "00000000-0000-0000-0000-000000000000", null, 0, Array.Empty<object>()),
        new(19, "ascii-encode", "ascii", 1, "héllo", null, 0, Array.Empty<object>()),
        new(20, "ascii-decode-error", "ascii", 0, (char)92 + "uzzzz", null, 0, Array.Empty<object>()),
        new(21, "ascii-validate-valid", "ascii", 2, "Hello, World!", null, 0, Array.Empty<object>()),
        new(22, "ascii-validate-invalid", "ascii", 2, (char)92 + "uzzzz", null, 0, Array.Empty<object>()),
        new(23, "empty-codec", "", 0, "Hello", null, 0, Array.Empty<object>()),
        new(24, "bad-codec", "rot13", 0, "Hello", null, 0, Array.Empty<object>()),
        new(25, "length-1000", "base16", 1, null, "ascii", 1000, Array.Empty<object>()),
        new(26, "length-8000", "base16", 1, null, "ascii", 8000, Array.Empty<object>()),
        new(27, "length-sleep-then-shout", "rot13", 1, null, "ascii", 1000, Array.Empty<object>()),
        new(28, "inp-encode", "base64", 1, "48656c6c6f", null, 0, new object[] { "input codec", "base16" }),
        new(29, "inp-null-reference", "base16", 1, "@@@", null, 0, new object[] { "input codec", "base64" }),
        new(30, "inp-bad-codec", "base64", 1, "48656c6c6f", null, 0, new object[] { "input codec", "rot13" }),
        new(31, "b4k-decode", "base4096", 0, "日本", null, 0, Array.Empty<object>()),
        new(32, "inp-int-value", "base64", 1, "48656c6c6f", null, 0, new object[] { "input codec", 7 }),
        new(33, "length-16000", "base16", 1, null, "ascii", 16000, Array.Empty<object>()),
        new(34, "uuid-validate-0x-prefix", "uuid", 2, "0x000000-0000-0000-0000-000000000000", null, 0, Array.Empty<object>()), // golden 336
        new(35, "uuid-validate-plus-prefix", "uuid", 2, "+0000000-0000-0000-0000-000000000000", null, 0, Array.Empty<object>()), // golden 337
        new(36, "uuid-validate-minus-prefix", "uuid", 2, "-0000000-0000-0000-0000-000000000000", null, 0, Array.Empty<object>()), // golden 338
        new(37, "uuid-validate-32hex", "uuid", 2, "abcdefABCDEF0123456789abcdefABCD", null, 0, Array.Empty<object>()), // golden 341
        new(38, "uuid-validate-0x-32", "uuid", 2, "0X000000000000000000000000000000", null, 0, Array.Empty<object>()), // golden 335
        new(39, "uuid-decode-32hex", "uuid", 0, "61006200630064006500660067006800", null, 0, Array.Empty<object>()), // golden 287
        new(40, "b64-decode-whitespace", "base64", 0, " Zm9v\n", null, 0, Array.Empty<object>()), // golden 368
        new(41, "b64-decode-lone-low", "base64", 0, "ANw=", null, 0, Array.Empty<object>()), // the bytes 00 DC: a lone U+DC00, no golden vector
        new(42, "b16-decode-non-parsable-at-end", "base16", 0, "0z", null, 0, Array.Empty<object>()), // golden 303's throw through base16: a hex digit then a character that is not
        new(43, "b4k-decode-too-long", "base4096", 0, null, "ascii", 65520, Array.Empty<object>()), // the escape's 0xFFF0-unit limit, the size group's throws
        new(44, "b4k-decode-bad-string", "base4096", 0, "é" + (char)0xD83D, null, 0, Array.Empty<object>()), // a run above U+007F ending in a lone high surrogate; golden 448's bare U+D800 is the count==1 arm
    };

    /// <summary>
    /// P4.F1.14's recording. Each call is made on a loaded, idle script's own API object from this
    /// thread, as the script thread makes it, with the engine clock frozen so the sleep a call sets
    /// reads exactly as <c>NextWakeup - now</c> (the pin's golden tests do the same). The chat
    /// throttle is on, so an error's shout takes its 15 ms and, a later sleep replacing an earlier
    /// one, replaces any length sleep before it. Every case records the result (or its length and
    /// SHA-256 when it is long), the exception that left the call, every DEBUG_CHANNEL shout and the
    /// effective sleep; the Rust walk in <c>halcyon.rs</c> must reproduce all of it.
    /// </summary>
    private static string RunStringCodec(string revision, bool yengine)
    {
        bool frozen = true;
        ulong now = (ulong)Environment.TickCount64;
        InWorldz.Phlox.Util.Clock.SetSourceForTesting(() => frozen ? now : (ulong)Environment.TickCount64);
        try
        {
            using var h = new SchedulerHarness(withYEngine: yengine);
            RequireEngines(h, yengine);
            Require(h.Engine.Name == "InWorldz.Phlox", "the codec run engine is " + h.Engine.Name);
            UUID item = h.RezScript("default { state_entry() { } }");
            var until = DateTime.UtcNow.AddSeconds(30);
            while (h.RunStateOf(item) != "Waiting")
            {
                if (DateTime.UtcNow >= until)
                    throw new InvalidOperationException("the codec script never loaded: " + h.RunStateOf(item));
                if (!h.PumpOnceBusy()) Thread.Sleep(1);
            }
            now = (ulong)Environment.TickCount64;
            Phlox.ScriptEngine.LSLSystemAPI api = h.ApiFor(item);
            var state = (RuntimeState)h.StateOf(item);

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + h.Engine.Name);
            foreach (CodecCase c in CodecCases)
            {
                Line(sb, "case " + c.N + " " + c.Name);
                string input = c.GenKind != null ? CodecGen(c.GenKind, c.GenN) : c.Input;
                string inputSpec =
                    c.GenKind != null
                        ? "gen " + c.GenKind + " " + c.GenN
                        : CodecHexOrDash(c.Input);
                var paramHex = c.Params.Select(p =>
                    p is int n
                        ? " int " + n.ToString(System.Globalization.CultureInfo.InvariantCulture)
                        : " " + CodecHex((string)p));
                Line(
                    sb,
                    "case " + c.N + " in codec " + CodecHexOrDash(c.Codec) + " op " + c.Op + " input "
                        + inputSpec + " params " + c.Params.Length + string.Concat(paramHex));

                state.RunState = RuntimeState.Status.Waiting;
                state.NextWakeup = 0;
                h.ClearSaid(item);
                string ret = null;
                Exception ex = null;
                try
                {
                    ret = api.iwStringCodec(input, c.Codec, c.Op, new LSLList(c.Params));
                }
                catch (Exception e)
                {
                    ex = e;
                }
                var errors = h.SaidOn.Where(m => m.Channel == 0x7FFFFFFF).Select(m => m.Message).ToList();
                int sleep = state.RunState == RuntimeState.Status.Sleeping ? (int)((long)state.NextWakeup - (long)now) : 0;

                // A P4.F1.14 call either throws out or answers a string; it never answers null
                // (the shout arms answer ""), so the result and the exception are exact opposites.
                Require(
                    (ex == null) == (ret != null),
                    "case " + c.N + " threw and returned " + (ret == null ? "null" : "a string"));
                if (ex != null)
                    Line(sb, "case " + c.N + " exc " + ex.GetType().FullName + " " + CodecHex(ex.Message));
                else if (ret!.Length > 400)
                    Line(sb, "case " + c.N + " retlen " + ret.Length + " retsha " + CodecSha(ret));
                else
                    Line(sb, "case " + c.N + " ret " + CodecHexOrDash(ret));
                foreach (string error in errors)
                    Line(sb, "case " + c.N + " err " + CodecHex(error));
                Line(sb, "case " + c.N + " sleep " + sleep);
            }
            return sb.ToString();
        }
        finally
        {
            frozen = false;
            InWorldz.Phlox.Util.Clock.SetSourceForTesting(null);
        }
    }

    /// <summary>The generator's <c>ascii</c> text (Golden/generator/Harness.cs Gen), rebuilt here.</summary>
    private static string CodecGen(string kind, int n)
    {
        Require(kind == "ascii", "the codec recording generates only the ascii text, not " + kind);
        const string pat = "The quick brown fox jumps over the lazy dog 0123456789. ";
        var sb = new StringBuilder(n + pat.Length);
        while (sb.Length < n) sb.Append(pat);
        return sb.ToString(0, n);
    }

    /// <summary>
    /// The recording's one string encoding: the string's raw UTF-16 code units, little-endian.
    /// Both the hex fields and the long-result digest go through it, so the C# recording and the
    /// Rust comparison write and hash the same bytes. Unlike
    /// <see cref="Encoding.Unicode.GetBytes(string)"/> it keeps a lone surrogate an input or a
    /// result carries, which GetBytes replaces with U+FFFD; <c>fixtures/codec-golden/cases.txt</c>
    /// stores its lone U+D800 input the same way.
    /// </summary>
    private static byte[] CodeUnits(string s)
    {
        var bytes = new byte[s.Length * 2];
        for (int i = 0; i < s.Length; i++)
        {
            bytes[2 * i] = (byte)s[i];
            bytes[2 * i + 1] = (byte)(s[i] >> 8);
        }
        return bytes;
    }

    private static string CodecHex(string s) => Hex(CodeUnits(s));

    private static string CodecHexOrDash(string s) => s.Length == 0 ? "-" : CodecHex(s);

    private static string CodecSha(string s) =>
        Convert.ToHexString(SHA256.HashData(CodeUnits(s))).ToLowerInvariant();}
