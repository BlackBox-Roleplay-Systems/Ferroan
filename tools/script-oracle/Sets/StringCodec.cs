// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// stringcodec.txt: P4.F1.14's, P4.F1.14b's, P4.F1.14c's and P4.F1.14d's
// iwStringCodec recording (Q349, Q350, Q351, Q352). One hundred twenty-six
// cases, each one call made directly on a loaded, idle script's own API object
// from this thread, as the script thread calls it, with the engine clock frozen
// so the sleep a call sets reads exactly as `NextWakeup - now`, and the chat
// throttle on, so an error's shout takes its 15 ms and, a later sleep replacing
// an earlier one, replaces any length sleep before it.
//
// How the lines read: `pin` and `engine` name the revision and the engine; each
// case opens with `case N <name>` and its call as `case N in codec <hex> op <0
// decode | 1 encode | 2 validate> input <hex or "gen ascii N"> params <count>`
// with every parameter appended as ` <hex>` or ` int <decimal>`; then the
// answer — `case N ret <hex>` of the result's raw UTF-16 code units, or
// `case N retlen` and `case N retsha` when it is longer than 400 units, or
// `case N ret null` when the call answers the null the pin's VM refuses to push
// (Q350's hash arm with an output codec `HasCodec` does not know:
// HalcyonStringCodec.cs 477-478 through 224, Interpreter.Actions.cs 28-31) —
// or, when the call threw, `case N exc <type> <hex of the message>`; then every
// `case N err <hex>` DEBUG_CHANNEL shout in order; then `case N sleep <ms>`,
// the effective sleep. All string payloads are the hex of the string's raw
// UTF-16 code units, little-endian, which keeps a lone surrogate an input or a
// result carries instead of replacing it the way `Encoding.Unicode.GetBytes`
// does.
//
// The Rust walk in `crates/ferroan-scripting/src/halcyon.rs`
// (`the_codec_cases_match_the_phlox_recording`) replays every case and compares
// each field above against the port; the inputs and the throws that leave the
// call are the pin's own golden vectors where one matches. The bound ids the
// call is refused under are in `docs/limits/script.codec-*.md`.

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
    /// list: empty for most cases, the <c>input codec</c> pairs of cases 28-32, and the
    /// <c>output codec</c> and <c>nonce</c> pairs and the input-codec pair Q350's hash arm
    /// reads or ignores from case 45 on. Q351's two arms read an <c>output codec</c> pair from
    /// case 74 on, and Q352's two read <c>salt</c>, <c>rounds</c>, <c>key</c>, <c>vector</c> and
    /// <c>key codec</c> pairs from case 104 on.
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
    ///
    /// Cases 45-73 are P4.F1.14b's hash names (Q350), and every one of them answers a behavior
    /// the row names or a wrong implementation would otherwise share with the right one: the
    /// five digests each name selects (<c>md5</c>, <c>sha1</c> and <c>sha128</c> as SHA-1,
    /// <c>sha2</c> and <c>sha256</c> as SHA-256, <c>sha384</c>, <c>sha512</c>), the six dashed
    /// names the arm accepts but <c>Hash</c>'s own switch does not know and so answers the empty
    /// string for (the plan's alias claim for <c>sha-1</c> and <c>sha-2</c> is not what the pin
    /// answers; <c>docs/found/Q350.md</c> records that), the nonce appended as
    /// <c>str + ":" + nonce</c> with its key lowered and its value not, the last matching pair
    /// winning, the upper-case codec name the entry's lowering reads, the output codec honored
    /// through <c>Encode</c> (base64 and the uuid padding), the empty input the arm hashes
    /// instead of answering as it is, the operation the arm ignores, the <c>input codec</c>
    /// bytes it ignores, the odd-length param list its scan skips, and the two bad-output-codec
    /// answers: the shout with the null the VM refuses to push and the script dies on (case 60),
    /// and the same shout with the empty string a dashed name's <c>Hash</c> default answers
    /// instead (case 61). Case 62 arms a 1,000-unit length sleep the shout's 15 ms replaces.
    /// Case 73 is the parked shout's length: a 450-character <c>output codec</c> value puts the
    /// shout at 518 units, past the 512 bytes every other shim message uses and under the pin's
    /// 1,024-byte <c>MaxChatBytes</c> cap, so the pin answers it whole and the engine's buffer for
    /// the parked shout carries that same cap — a buffer at the 512-byte convention cuts it and
    /// <c>tests/codec_hashes.rs</c> goes red (LSLSystemAPI.cs 662, 1563, 1570-1582).
    ///
    /// Cases 104-126 are P4.F1.14d's <c>aes-key</c> and <c>aes</c> arms (Q352), and they carry
    /// every behavior the row's Oracle paragraph names: the derivation at the default rounds and
    /// at 200, whose wakes are <c>Math.Max(100, rounds)</c>; the blank password; the missing
    /// salt; the salt under eight bytes; one <c>aes</c> encrypt and the decrypt that matches it;
    /// and the short vector. The rest are the faces a wrong implementation would share with the
    /// right one by accident — the 1024 cap against the 1025 shout, the unreadable
    /// <c>rounds</c> whose <c>FormatException</c> kill that shout must not be confused with, the
    /// blank salt's shout against the two salt kills, this arm's <c>base4096</c> default against
    /// the <c>aes-key</c> arm's <c>base16</c>, the sixteen-byte key an Aes256-only port refuses,
    /// the encrypt's key-size kill against the decrypt's empty-string answer for a wrong key, and
    /// the vector's own hex decode sitting outside the decrypt's catch. Every case is the pin's
    /// golden vector except 105, whose <c>rounds</c> the pin's generator never wrote;
    /// <c>docs/found/Q352.md</c> records how that one's key text was derived.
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
        // P4.F1.14b's hash names (Q350). The arm runs for every operation and reads
        // `output codec` (default base16) and `nonce` from the extra params; `Hash`
        // hashes the UTF-8 of `str` or `str + ":" + nonce` and encodes the digest.
        new(45, "md5-encode", "md5", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(46, "sha256-encode", "sha256", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(47, "md5-nonce", "md5", 1, "Hello, World!", null, 0, new object[] { "nonce", "salt42" }),
        new(48, "sha256-nonce", "sha256", 1, "Hello, World!", null, 0, new object[] { "nonce", "salt42" }),
        // The alias pairs on the same bytes. `sha1` answers the SHA-1 digest and `sha-1`
        // answers the empty string: the arm's case labels (184-196) carry the dashed
        // names, but `Hash`'s switch (884-902) knows only the undashed ones, so a dashed
        // name reaches its default (901-902). The pair records what the pin answers, not
        // what the plan's prose claims.
        new(49, "sha1-encode", "sha1", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(50, "sha-1-encode", "sha-1", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(51, "sha-256-encode", "sha-256", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(52, "sha-2-encode", "sha-2", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(53, "sha-128-encode", "sha-128", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(54, "sha-384-encode", "sha-384", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(55, "sha-512-encode", "sha-512", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        // The remaining undashed names: each proves the digest the name selects, so an
        // implementation mapping one onto another's digest does not match.
        new(56, "sha128-encode", "sha128", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(57, "sha2-encode", "sha2", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(58, "sha384-encode", "sha384", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(59, "sha512-encode", "sha512", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        // The bad output codec, both faces. Case 60: the shout, the 15 ms, and the null
        // the VM refuses to push (the script dies on it at the engine; the null is the
        // fact the VM acts on). Case 61: the same shout for a dashed name, but `Hash`'s
        // default answers the empty string before `Encode` ever sees the codec, so the
        // script lives — an implementation answering null for every bad output codec
        // does not match.
        new(60, "md5-bad-output-codec", "md5", 1, "Hello, World!", null, 0, new object[] { "output codec", "rot13" }),
        new(61, "sha-1-bad-output-codec", "sha-1", 1, "Hello, World!", null, 0, new object[] { "output codec", "rot13" }),
        // A 1,000-unit input arms the `(1000 / 100) * 5` length sleep (99-101) and the
        // shout's `ChatSleep` replaces it, so the recorded sleep is the 15 and not the 50.
        new(62, "md5-length-sleep-then-shout", "md5", 1, null, "ascii", 1000, new object[] { "output codec", "rot13" }),
        // The arm has no empty-input answer of the ascii and default arms: the empty
        // string hashes, to the digest of nothing.
        new(63, "md5-empty-input", "md5", 1, "", null, 0, Array.Empty<object>()),
        // The arm reads neither the operation nor the `input codec` bytes: decode and
        // validate operations hash (cases 64-65), and case 71's scan-decoded bytes are
        // ignored for the original string.
        new(64, "md5-op-decode", "md5", 0, "Hello, World!", null, 0, Array.Empty<object>()),
        new(65, "md5-op-validate", "md5", 2, "Hello, World!", null, 0, Array.Empty<object>()),
        // The entry lowers the codec name (106); the arm lowers the param key but not
        // its value (204-205); the loop does not break, so the last matching pair wins
        // (206-217); and the scan runs only on an even list (199), which case 72's odd
        // one is, so its `nonce` pair is never read.
        new(66, "md5-upper-case-name", "MD5", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(67, "md5-mixed-case-nonce", "md5", 1, "Hello, World!", null, 0, new object[] { "Nonce", "MiXeD" }),
        new(68, "md5-nonce-last-wins", "md5", 1, "Hello, World!", null, 0, new object[] { "nonce", "first", "nonce", "second" }),
        // The output codec flows through `Encode` (904): base64 of the digest, and the
        // uuid's base16 padded with dashes at 32 characters.
        new(69, "sha256-output-base64", "sha256", 1, "Hello, World!", null, 0, new object[] { "output codec", "base64" }),
        new(70, "md5-output-uuid", "md5", 1, "Hello, World!", null, 0, new object[] { "output codec", "uuid" }),
        new(71, "md5-input-codec-ignored", "md5", 1, "48006500", null, 0, new object[] { "input codec", "base16" }),
        new(72, "md5-odd-params-skipped", "md5", 1, "Hello", null, 0, new object[] { "nonce", "x", "output" }),
        // The parked shout's own length. The value is script-supplied text the arm echoes
        // verbatim (219-222), and 450 of its characters put the shout at 518 UTF-16 units:
        // past the 512 bytes every other shim message uses, and still under the pin's
        // `MaxChatBytes` cap of 1,024 UTF-8 bytes, which `ShoutError` applies through
        // `CapUtf8Bytes` (LSLSystemAPI.cs 662, 1563, 1570-1582) and which this shout
        // therefore answers whole. The engine's buffer for the parked shout carries that
        // same cap, so the two speak the same text; a buffer left at the 512-byte
        // convention cuts this one seven bytes short and `tests/codec_hashes.rs` goes red.
        new(73, "md5-bad-output-codec-long-shout", "md5", 1, "Hello, World!", null, 0, new object[] { "output codec", new string('x', 450) }),
        // P4.F1.14c's gzip and ascii-zip arms (Q351). Each case answers a behavior
        // the two arms share with a wrong implementation only by accident: the
        // gzip arm's default output codec and the one a param names (the value
        // not lowered, the key lowered), the first matching pair winning where the
        // hash arm's last one does, the odd-length list whose scan is skipped, the
        // empty input answering as it is before the codec scan runs, the lone
        // surrogate the compressor's input replaces with U+FFFD, the astral pair
        // the encoder holds as its two units, the corrupt-stream and null-alphabet
        // throws with their Framework texts, the first-member-only and truncated
        // stream answers, and the 15 ms a bad output codec's shout takes. The
        // ascii-zip cases are the 15-bit packing in both directions: the escaped
        // text a non-ASCII input becomes, the pair held as a pair and the lone
        // surrogate escaped as text (no substitution on this arm), the operation
        // the arm has no branch for answering empty, the empty input, and the
        // three throws and odd answers a character the encode never wrote draws.
        // The inputs and throws are the pin's own golden vectors where one
        // matches; case 88 is the pin's 711 paired with 707's params, a case no
        // golden vector holds.
        new(74, "gzip-encode-base4096", "gzip", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(75, "gzip-decode-base4096", "gzip", 0, "\u1ff8\ubc38\ue030\ue030\ue030\ue034\ue03f\u3db0\u4e36\u5f38\ue07c\u2dfc\ue1b1\ue436\ue178\u6df0\u2c35\ue434\ued3a\u5cf0\u2e33\u2c30\ue03b\u8efe\u6f7f\u8c7a\ue030\ue030", null, 0, Array.Empty<object>()),
        new(76, "gzip-encode-base64", "gzip", 1, "Hello, World!", null, 0, new object[] { "output codec", "base64" }),
        new(77, "gzip-bad-output-codec", "gzip", 1, "Hello, World!", null, 0, new object[] { "output codec", "rot13" }),
        new(78, "gzip-decode-null-alphabet", "gzip", 0, "@@@", null, 0, new object[] { "output codec", "base64" }),
        new(79, "gzip-decode-bad-magic", "gzip", 0, "SGVsbG8=", null, 0, new object[] { "output codec", "base64" }),
        new(80, "gzip-decode-bad-base4096", "gzip", 0, "hello", null, 0, Array.Empty<object>()),
        new(81, "gzip-decode-bad-crc", "gzip", 0, "1f8b08000000000004004b63c8642862286628610000000000000a000000", null, 0, new object[] { "output codec", "base16" }),
        new(82, "gzip-decode-bad-size", "gzip", 0, "1f8b08000000000004004b63c86428622866286100009bb8e48400000000", null, 0, new object[] { "output codec", "base16" }),
        new(83, "gzip-decode-first-member", "gzip", 0, "1f8b08000000000004004b63c86428622866286100009bb8e4840a0000001f8b08000000000004002b6648654866c867c863486100001b6e61620c000000", null, 0, new object[] { "output codec", "base16" }),
        new(84, "gzip-decode-truncated", "gzip", 0, "1f8b08000000000004004b63c86428622866286100009bb8e484", null, 0, new object[] { "output codec", "base16" }),
        new(85, "gzip-first-output-codec-wins", "gzip", 1, "Hello", null, 0, new object[] { "Output Codec", "base64", "output codec", "base16" }),
        new(86, "gzip-odd-params-skipped", "gzip", 1, "Hello", null, 0, new object[] { "output codec", "base64", "x" }),
        new(87, "gzip-op-validate-empty", "gzip", 2, "Hello", null, 0, Array.Empty<object>()),
        new(88, "gzip-empty-input-with-bad-codec", "gzip", 1, "", null, 0, new object[] { "output codec", "rot13" }),
        new(89, "gzip-encode-lone-surrogate", "gzip", 1, "lone " + (char)0xD800 + " surrogate", null, 0, Array.Empty<object>()),
        new(90, "gzip-decode-astral", "gzip", 0, "\u1ff8\ubc38\ue030\ue030\ue030\ue034\ue03b\u3efd\ucc77\ue13f\u8c72\u1e75\u2c79\u7cb1\u9ff2\u1e3b\u2c79\u3c31\ue039\u7d71\u6ff3\u5c70\ue030\ue030", null, 0, Array.Empty<object>()),
        new(91, "azip-encode", "ascii-zip", 1, "Hello, World!", null, 0, Array.Empty<object>()),
        new(92, "azip-decode", "ascii-zip", 0, "㑥䙬䞬⁗䟲䙤₠=", null, 0, Array.Empty<object>()),
        new(93, "azip-encode-non-ascii", "ascii-zip", 1, "héllo wörld ✓ 日本語", null, 0, Array.Empty<object>()),
        new(94, "azip-decode-non-ascii", "ascii-zip", 0, "䑜䪰⡥ⳬ䙯⁷㹵⠰䌶䥬䈠㹵⤷⢳⁜䪶⫥⫝̸䪶⮲䇜䪸䂹䊠=", null, 0, Array.Empty<object>()),
        new(95, "azip-encode-astral", "ascii-zip", 1, "😀 emoji", null, 0, Array.Empty<object>()),
        new(96, "azip-encode-lone-surrogate", "ascii-zip", 1, "lone " + (char)0xD800 + " surrogate", null, 0, Array.Empty<object>()),
        new(97, "azip-op-validate-empty", "ascii-zip", 2, "Hello, World!", null, 0, Array.Empty<object>()),
        new(98, "azip-empty-input", "ascii-zip", 0, "", null, 0, Array.Empty<object>()),
        new(99, "azip-op3", "ascii-zip", 3, "abc", null, 0, Array.Empty<object>()),
        new(100, "azip-decode-lone-equals", "ascii-zip", 0, "=", null, 0, Array.Empty<object>()),
        new(101, "azip-decode-odd", "ascii-zip", 0, "A", null, 0, Array.Empty<object>()),
        new(102, "azip-decode-control", "ascii-zip", 0, "䩡䄉䝬ᕣ䤍", null, 0, Array.Empty<object>()),
        // Case 103 pairs with 77 and holds the face no golden vector holds: the
        // shout carries the output codec value verbatim, the scan having lowered
        // the key only (169, 171). A port that lowered the value too would shout
        // rot13 here and go red on this case alone.
        new(103, "gzip-bad-output-codec-upper", "gzip", 1, "Hello", null, 0, new object[] { "output codec", "ROT13" }),
        // P4.F1.14d's aes-key and aes arms (Q352). Each case answers a behavior the row names,
        // or one a wrong implementation would share with the right one only by accident: the
        // derivation's wake is `Math.Max(100, rounds)`, so 100, 200 and 1024 are three answers
        // and not one; the blank password, the blank salt and the rounds past 1024 each shout
        // and leave the script running with no derivation behind them; the missing salt and the
        // salt under eight bytes leave the call with the Framework's own two texts and kill the
        // script; the unreadable rounds kills with a third text, which the out-of-range shout
        // must not be confused with; the aes arm's encrypt kills on a bad key size where its
        // decrypt answers the empty string for a wrong one; and the vector's own hex decode sits
        // outside the decrypt's catch, so a non-hex vector kills on that path too. The inputs,
        // params and answers are the pin's golden vectors, and the comment on each line names
        // the one it is, except case 105's rounds, which the pin's generator never wrote.
        new(104, "aeskey-default-rounds", "aes-key", 1, "password", null, 0, new object[] { "salt", "saltsalt" }), // golden 988: the default eight rounds, wake 100
        new(105, "aeskey-rounds-200", "aes-key", 1, "password", null, 0, new object[] { "salt", "saltsalt", "rounds", "200" }), // wake 200; no golden carries this rounds, docs/found/Q352.md derives the key text
        new(106, "aeskey-rounds-1024", "aes-key", 1, "password", null, 0, new object[] { "salt", "saltsalt", "rounds", "1024" }), // golden 997: the cap admits, wake 1024
        new(107, "aeskey-blank-password", "aes-key", 1, "", null, 0, new object[] { "salt", "saltsalt" }), // golden 1022: the shout, "" and 15 ms, no derivation
        new(108, "aeskey-blank-salt", "aes-key", 1, "password", null, 0, new object[] { "salt", "" }), // golden 1015: a shout and the script lives, not the two kills below
        new(109, "aeskey-no-salt", "aes-key", 1, "password", null, 0, Array.Empty<object>()), // golden 1016: ArgumentNullException("value"), the script dies
        new(110, "aeskey-short-salt", "aes-key", 1, "password", null, 0, new object[] { "salt", "abc" }), // golden 1017: ArgumentException, and its own text
        new(111, "aeskey-rounds-out-of-range", "aes-key", 1, "password", null, 0, new object[] { "salt", "saltsalt", "rounds", "1025" }), // golden 998: the shout against case 106's admission
        new(112, "aeskey-rounds-unreadable", "aes-key", 1, "password", null, 0, new object[] { "salt", "saltsalt", "rounds", "abc" }), // golden 1001: FormatException, a kill and not case 111's shout
        new(113, "aeskey-output-codec-base64", "aes-key", 1, "password", null, 0, new object[] { "salt", "saltsalt", "output codec", "base64" }), // golden 1008: the arm's output codec flows through Encode
        new(114, "aeskey-rounds-last-wins", "aes-key", 1, "password", null, 0, new object[] { "salt", "saltsalt", "rounds", "4", "rounds", "500" }), // golden 1033: wake 500, where the gzip arm's first-wins answers 4
        new(115, "aeskey-bad-output-codec", "aes-key", 1, "password", null, 0, new object[] { "salt", "saltsalt", "output codec", "rot13" }), // golden 1012: the shout carries the value verbatim, "" and the script lives
        new(116, "aes-encrypt-base16", "aes", 1, "Hello, World!", null, 0, new object[] { "key", "465a78ac43f54af013fbb9a7f6bd150a402367233e65d4df971ffbf93a4bd125", "vector", "000102030405060708090a0b0c0d0e0f", "output codec", "base16" }), // golden 1084
        new(117, "aes-decrypt-base16", "aes", 0, "438f77a498ca45fb90f6781034ebc9c1ae6a2d21d817e113f506f8a96b49852f", null, 0, new object[] { "key", "465a78ac43f54af013fbb9a7f6bd150a402367233e65d4df971ffbf93a4bd125", "vector", "000102030405060708090a0b0c0d0e0f", "output codec", "base16" }), // golden 1085: case 116 read back
        new(118, "aes-encrypt-default-codec", "aes", 1, "Hello, World!", null, 0, new object[] { "key", "465a78ac43f54af013fbb9a7f6bd150a402367233e65d4df971ffbf93a4bd125", "vector", "000102030405060708090a0b0c0d0e0f" }), // golden 1036: this arm's base4096 default against case 104's base16
        new(119, "aes-short-vector", "aes", 1, "Hello", null, 0, new object[] { "key", "465a78ac43f54af013fbb9a7f6bd150a402367233e65d4df971ffbf93a4bd125", "vector", "000102030405060708090a0b0c0d0e0", "output codec", "base64" }), // golden 1211: 31 characters, the shout and "" and 15 ms
        new(120, "aes-blank-key", "aes", 1, "Hello", null, 0, new object[] { "vector", "000102030405060708090a0b0c0d0e0f" }), // golden 1214: the blank-or-missing shout, a different text from case 119's
        new(121, "aes-bad-output-codec", "aes", 1, "Hello", null, 0, new object[] { "key", "465a78ac43f54af013fbb9a7f6bd150a402367233e65d4df971ffbf93a4bd125", "vector", "000102030405060708090a0b0c0d0e0f", "output codec", "rot13" }), // golden 1217: "" and the script lives, not the hash arm's null
        new(122, "aes-encrypt-key16", "aes", 1, "Hello", null, 0, new object[] { "key", "000102030405060708090a0b0c0d0e0f", "vector", "000102030405060708090a0b0c0d0e0f", "output codec", "base64" }), // golden 1205: the second key size, which an Aes256-only port answers with case 123's kill
        new(123, "aes-encrypt-bad-key-size", "aes", 1, "Hello", null, 0, new object[] { "key", "0001020304050607", "vector", "000102030405060708090a0b0c0d0e0f", "output codec", "base64" }), // golden 1208: the encrypt kill, against case 124's decrypt empty
        new(124, "aes-decrypt-wrong-key", "aes", 0, "vPZqRxFaaqjl5o6Cz9JPHr4mml9GcFigbEvduxm2BKA=", null, 0, new object[] { "key", "000102030405060708090a0b0c0d0e0f000102030405060708090a0b0c0d0e0f", "vector", "000102030405060708090a0b0c0d0e0f", "output codec", "base64" }), // golden 1227: a well-formed payload under the wrong key answers "" and the script lives
        new(125, "aes-decrypt-bad-vector", "aes", 0, "SGVsbG8=", null, 0, new object[] { "key", "465a78ac43f54af013fbb9a7f6bd150a402367233e65d4df971ffbf93a4bd125", "vector", "zz0102030405060708090a0b0c0d0e0f", "output codec", "base64" }), // golden 1213: the vector's hex decode is outside the catch, so this kills on the decode path too
        new(126, "aes-op-unnamed", "aes", 3, "Hello", null, 0, new object[] { "key", "465a78ac43f54af013fbb9a7f6bd150a402367233e65d4df971ffbf93a4bd125", "vector", "000102030405060708090a0b0c0d0e0f" }), // golden 1222: the operation the arm names neither branch for, "" and no shout
    };

    /// <summary>
    /// P4.F1.14's and P4.F1.14b's recording (Q349, Q350). Each call is made on a loaded, idle
    /// script's own API object from this thread, as the script thread makes it, with the engine clock
    /// frozen so the sleep a call sets reads exactly as <c>NextWakeup - now</c> (the pin's golden
    /// tests do the same). The chat throttle is on, so an error's shout takes its 15 ms and, a later
    /// sleep replacing an earlier one, replaces any length sleep before it. Every case records the
    /// result (or its length and SHA-256 when it is long, or the null the VM refuses to push), the
    /// exception that left the call, every DEBUG_CHANNEL shout and the effective sleep; the Rust walk
    /// in <c>halcyon.rs</c> must reproduce all of it.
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

                // A call throws out, answers a string, or — since P4.F1.14b's hash arm —
                // answers null: the hash with an output codec `HasCodec` does not know,
                // which `Encode` answers null for (477-478) and the VM refuses to push
                // (Interpreter.Actions.cs 28-31), the script dying on it at the engine.
                // A throwing call still answers no string, so the exception and a null
                // answer travel together only as "no string"; the null's own face — the
                // shout that preceded it and the sleep it took — is in the err and sleep
                // lines below, which the Rust walk compares.
                Require(
                    ex == null || ret == null,
                    "case " + c.N + " threw and returned " + (ret == null ? "null" : "a string"));
                if (ex != null)
                    Line(sb, "case " + c.N + " exc " + ex.GetType().FullName + " " + CodecHex(ex.Message));
                else if (ret == null)
                    Line(sb, "case " + c.N + " ret null");
                else if (ret.Length > 400)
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
