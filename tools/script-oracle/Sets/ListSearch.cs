// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// list-search.txt: P4.F2.3's list search (Q356). One llSay line per case,
// the case name and the (string) text of the index the search answers, for
// llListFindList, llListFindListNext and llListFindStrided: forty-seven
// cases on the plan's mixed-type list and the five-element int list the
// stride cases run on. list-search.lsl is the script and
// list-search-cases.txt the name and expression of every line, from the same
// case list. The run is the said-case run's (RunSaidCases in Program.cs): the
// tool asserts the count, the channel and the script's Waiting state after a
// fixed window. The Rust compare in
// crates/ferroan-scripting/tests/list_search.rs replays each case on the
// Ferroan engine and reads the same index back. All three functions compare
// the elements' .NET ToString() text and not the six-digit LSL string
// GetLSLStringItem gives (LSLList.cs 437-463 against LSLSystemAPI.cs
// 16241-16299), so the recording carries the cases that tell the two rules
// apart.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ListSearchSet : RecordingSet
    {
        public override string Name => "list-search";

        public override string Record(string revision, bool yengine) =>
            RunSaidCases(revision, yengine, "list-search", ListSearchScript(), ListSearchCases.Length);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("list-search.lsl", ListSearchScript()),
                ("list-search-cases.txt", ListSearchCasesText()),
            };
    }

    // ── List search (P4.F2.3) ────────────────────────────────────────────────

    // The two bases the search cases run on. The first is the plan's: an int 1
    // and a float 1.0, which .NET's ToString() renders the same ("1") and the
    // six-digit LSL string GetLSLStringItem renders differently ("1" and
    // "1.000000"), so the index the pin answers is what tells the two compare
    // rules apart (LSLList.cs 437-463 against LSLSystemAPI.cs 16241-16299).
    // It carries a vector and a rotation too, whose ToString() texts are
    // "<4, 5, 6>" and "<1, 2, 3, 4>" — the components' own texts, not the
    // six-digit forms. The second is five ints, for the stride cases: a start
    // that is not a multiple of the stride answers where a walk over the
    // multiples answers nothing.
    //
    // The returned index is the only value these three functions produce, so
    // every case records it and nothing is collapsed: a compare rule, a clamp
    // or a stride that is wrong moves the index, and -1 where the pin answers
    // a hit is as visible as the reverse.
    private const string SearchBase = "[1, 1.0, \"x\", <4,5,6>, 2.5, \"z\", 8]";
    private const string StrideBase = "[1, 2, 3, 4, 5]";

    private static readonly (string Name, string Expr)[] ListSearchCases =
    {
        // llListFindList (16241-16255): the first start the test fits in.
        ("find_int", $"llListFindList({SearchBase}, [2.5])"),
        // The pin's compare is ToString(), so the int 1 at index 0 answers for
        // a float test. The six-digit rule would answer 1, where the float 1.0
        // is; both directions are recorded so neither rule can pass.
        ("find_tostring_down", $"llListFindList({SearchBase}, [1.0])"),
        ("find_tostring_up", $"llListFindList([1.0, 1], [1])"),
        ("find_tostring_pair", $"llListFindList({SearchBase}, [1, 1.0])"),
        ("find_string", $"llListFindList({SearchBase}, [\"z\"])"),
        // A vector's ToString() is "<4, 5, 6>", so the vector answers for
        // itself and for that text as a string, and not for the six-digit
        // form the LSL string cast gives.
        ("find_vector", $"llListFindList({SearchBase}, [<4,5,6>])"),
        ("find_vector_text", $"llListFindList({SearchBase}, [\"<4, 5, 6>\"])"),
        ("find_sixdigit_text", $"llListFindList({SearchBase}, [\"<4.000000, 5.000000, 6.000000>\"])"),
        ("find_rotation", $"llListFindList([<1,2,3,4>, 7], [<1,2,3,4>])"),
        // The six below reach the vector and rotation branches at a position
        // that is NOT the first one compared. `find_vector_text` above is a
        // one-element test and `findnext_pair` puts a vector on both sides of
        // the same position, so neither can tell a branch whose text is built
        // from the previous element's: with one element there is nothing to
        // carry over, and with the same kind on both sides the two carry over
        // alike and still compare equal. The pin compares one element's
        // `ToString()` against another element's and nothing carries over
        // (LSLSystemAPI.cs 16249-16250), so a branch that appended to the
        // caller's reused string answers -1 where the pin answers 0 whenever
        // the two sides differ in kind at that position.
        //
        // The first four put the kind-differing element after an earlier match,
        // on one side or the other. The two `*_pair_text` cases carry it one
        // element further: two vectors or two rotations on one side against
        // their two texts on the other, where the corruption reaches the second
        // comparison as well, because only another vector or rotation appends
        // too — a string element assigns and so wipes what the last one left.
        // That is why those two, and not a vector-then-string shape, are the
        // cases that pin the carry-over past one element. The last is the
        // negative at the same position, where the texts genuinely differ and
        // the pin answers -1.
        ("find_vector_after_match", $"llListFindList({SearchBase}, [1, 1.0, \"x\", \"<4, 5, 6>\"])"),
        ("find_vector_text_after_match", $"llListFindList([\"a\", \"<1, 2, 3>\"], [\"a\", <1,2,3>])"),
        ("find_vector_pair_text", $"llListFindList([<1,2,3>, <4,5,6>], [\"<1, 2, 3>\", \"<4, 5, 6>\"])"),
        ("find_rotation_after_match", $"llListFindList([\"a\", <1,2,3,4>], [\"a\", \"<1, 2, 3, 4>\"])"),
        ("find_rotation_pair_text", $"llListFindList([<1,2,3,4>, <5,6,7,8>], [\"<1, 2, 3, 4>\", \"<5, 6, 7, 8>\"])"),
        ("find_vector_after_match_miss", $"llListFindList({SearchBase}, [1, 1.0, \"x\", \"<4, 5, 7>\"])"),
        // The compare is the element's own text, so a negative float's text
        // carries its sign and a wide one keeps the exponent. These four ask
        // for the text .NET 10 writes — "-1.5", "-1E-05", "123456790", the
        // shortest decimal that reads back as 123456789.0f — so a formatter
        // that lost the sign, the exponential rule or the fixed-notation
        // padding answers -1 where the pin answers 0.
        ("find_negative_float", "llListFindList([-1.5, 2.5], [-1.5])"),
        ("find_negative_text", $"llListFindList([-1.5], [\"-1.5\"])"),
        ("find_exponential_text", $"llListFindList([-0.00001], [\"-1E-05\"])"),
        ("find_padded_text", $"llListFindList([123456789.0], [\"123456790\"])"),
        // The two notation boundaries and the zero-padding branch behind the
        // lower one, each asked for the text .NET 10 writes. 0.5 and 0.0001
        // are fixed with nothing before the point — the second is the last
        // decimal exponent the fixed rule keeps — and 100000000 is the last
        // exponent it keeps while 1000000000 is the first it does not, which is
        // the only case that reaches the exponent's '+' sign. Without these four
        // a formatter that lost the zero padding, the sign or either threshold
        // would still match the recording.
        ("find_fixed_below_one", "llListFindList([0.5], [\"0.5\"])"),
        ("find_fixed_four_places", "llListFindList([0.0001], [\"0.0001\"])"),
        ("find_fixed_upper_bound", "llListFindList([100000000.0], [\"100000000\"])"),
        ("find_exponential_upper_bound", "llListFindList([1000000000.0], [\"1E+09\"])"),
        // These three, with `findstrided_off_multiple` and `findstrided_test_longer`
        // below, are the five expressions the quanta session test runs through
        // `llcompat` in Luau syntax (`tests/list_search.rs` reads its five expected
        // indices from this recording instead of writing them out), so the LSL and
        // the quanta environment are pinned to the same answers. The agreement is
        // not free: a Luau table holds doubles where an LSL list holds integers,
        // and the two meet only because the pin's compare is the element's text,
        // which renders `1` and `1.0` alike.
        ("find_small_hit", "llListFindList([1, 2, 3], [2])"),
        ("find_small_miss", "llListFindList([1, 2, 3], [9])"),
        ("findnext_offset_one", "llListFindListNext([1, 2, 1], [1], 1)"),
        // A key element is the pin's UUID text. The engine stores a key as the
        // 16 compact bytes when its string parses as a UUID and as the stored
        // text otherwise (llsl.cpp 1231-1252), so the pair case alone would
        // pass under either text — both sides are read the same way. The two
        // text cases ask for the dashed form in lower and in upper case, which
        // is what tells the stored forms and the case apart, and the last one
        // asks for a key whose first compact byte is a NUL, where reading the
        // bytes as text answers the empty text rather than the UUID.
        // The recording cannot ask llGetOwner() for a key: Ferroan's engine
        // environment does not implement it, so the case would not replay
        // (docs/found/Q356.md).
        ("find_key_pair", "llListFindList([(key)\"67453df5-b1a1-4c75-9e0f-0a1b2c3d4e5f\", 1], [(key)\"67453df5-b1a1-4c75-9e0f-0a1b2c3d4e5f\"])"),
        ("find_key_text_lower", "llListFindList([(key)\"67453df5-b1a1-4c75-9e0f-0a1b2c3d4e5f\"], [\"67453df5-b1a1-4c75-9e0f-0a1b2c3d4e5f\"])"),
        ("find_key_text_upper", "llListFindList([(key)\"67453df5-b1a1-4c75-9e0f-0a1b2c3d4e5f\"], [\"67453DF5-B1A1-4C75-9E0F-0A1B2C3D4E5F\"])"),
        ("find_key_leading_zero", "llListFindList([(key)\"001b2c3d-4e5f-6789-abcd-ef0123456789\"], [\"001b2c3d-4e5f-6789-abcd-ef0123456789\"])"),
        // The four above all cast a string the engine parses as a UUID, so the
        // key is stored in its compact sixteen-byte form and the element's text
        // comes from the engine's own expansion of it. The two below cast a
        // string it cannot parse, which is the other half of the same flag: the
        // engine keeps the stored text and the element's text is that text. The
        // first draft of this row discarded the flag and took one path for every
        // key, which was wrong for the compact form; this branch is the half
        // that draft left alone and no case reached. The pin takes the cast and
        // answers 0 against the string the key keeps and -1 against another, so
        // the branch is pinned by the recording rather than argued.
        ("find_key_nonuuid_text", "llListFindList([(key)\"abc\"], [\"abc\"])"),
        ("find_key_nonuuid_text_miss", "llListFindList([(key)\"abc\"], [\"zzz\"])"),
        // NaN and the two infinities have texts of their own in .NET, and the
        // compiler cannot write them as float literals, so they are made at run
        // time the way the F1.2 run makes them.
        ("find_nan_text", "llListFindList([llSqrt(-1.0)], [\"NaN\"])"),
        ("find_infinity_text", "llListFindList([llPow(0.0,-1.0)], [\"Infinity\"])"),
        ("find_negative_infinity_text", "llListFindList([0.0 - llPow(0.0,-1.0)], [\"-Infinity\"])"),
        ("find_last", $"llListFindList({SearchBase}, [8])"),
        ("find_missing", $"llListFindList({SearchBase}, [9])"),
        ("find_partial", $"llListFindList({SearchBase}, [1.0, \"x\"])"),
        // An empty test, a test longer than the source and an empty source are
        // all -1 before any compare.
        ("find_empty_test", $"llListFindList({SearchBase}, [])"),
        ("find_longer_test", $"llListFindList([1, 2], [1, 2, 3])"),
        ("find_empty_src", $"llListFindList([], [1])"),
        ("find_both_empty", $"llListFindList([], [])"),
        // llListFindListNext (16257-16273): the same guards, then a negative
        // offset clamped up to 0. It does not count from the end.
        ("findnext_zero", $"llListFindListNext({SearchBase}, [2.5], 0)"),
        ("findnext_negative", $"llListFindListNext([1, 2, 1], [1], -5)"),
        ("findnext_clamped", $"llListFindListNext({SearchBase}, [1.0], -3)"),
        ("findnext_skips", $"llListFindListNext({SearchBase}, [1.0], 1)"),
        ("findnext_pair", $"llListFindListNext({SearchBase}, [\"x\", <4,5,6>], 1)"),
        ("findnext_past", $"llListFindListNext({SearchBase}, [1.0], 9)"),
        ("findnext_at_bound", $"llListFindListNext({SearchBase}, [8], 6)"),
        ("findnext_missing", $"llListFindListNext({SearchBase}, [9], 0)"),
        ("findnext_empty_test", $"llListFindListNext({SearchBase}, [], 0)"),
        ("findnext_longer_test", $"llListFindListNext([1, 2], [1, 2, 3], 0)"),
        // llListFindStrided (16275-16299): a stride under 1 is taken as 1, a
        // test longer than the stride is -1, and a negative bound has the
        // length added once before the start clamps up to 0 and the end down
        // to the last index. The walk starts at the clamped start and steps by
        // the stride, so it is not the walk over the stride's multiples.
        ("findstrided_stride_zero", $"llListFindStrided({StrideBase}, [2], 0, 4, 0)"),
        ("findstrided_stride", $"llListFindStrided({StrideBase}, [3], 0, 4, 2)"),
        // The start is 1, not a multiple of the stride: the walk is 1 and 3,
        // and index 3 holds 4. A walk over the multiples of 2 would answer -1.
        ("findstrided_off_multiple", $"llListFindStrided({StrideBase}, [4], 1, 4, 2)"),
        ("findstrided_pair", $"llListFindStrided({StrideBase}, [1, 2], 0, 4, 2)"),
        // The walk is 0, 2 and 4 — the values 1, 3 and 5 — so the 2 at index 1
        // is never reached. A port that stepped by one instead of by the
        // stride would answer 1; the case above and `findstrided_off_multiple`
        // together pin the step to the stride from the clamped start.
        ("findstrided_stride_skips", $"llListFindStrided({StrideBase}, [2], 0, 4, 2)"),
        // A test longer than the stride cannot fit at one stride position.
        ("findstrided_test_longer", $"llListFindStrided({StrideBase}, [1, 2], 0, 4, 1)"),
        ("findstrided_negative_start", $"llListFindStrided({StrideBase}, [5], -2, 4, 1)"),
        // A negative start that resolves past every match: -1 + 5 = 4, and the
        // one start the bound admits holds 5, so the 1 at index 0 is never
        // reached. A port that clamped the start to 0 would answer 0.
        ("findstrided_neg_start_past", $"llListFindStrided({StrideBase}, [1], -1, 4, 1)"),
        ("findstrided_negative_end", $"llListFindStrided({StrideBase}, [4], 0, -2, 1)"),
        // A negative end that resolves before the start: -3 + 5 = 2, and the
        // start 3 is past the bound 2, so nothing is compared. A port that
        // clamped the end up to the start would answer 2.
        ("findstrided_end_before_start", $"llListFindStrided({StrideBase}, [3], 3, -3, 1)"),
        ("findstrided_start_past", $"llListFindStrided({StrideBase}, [1], 9, 9, 1)"),
        ("findstrided_end_past", $"llListFindStrided({StrideBase}, [1], 0, 9, 1)"),
        ("findstrided_empty_test", $"llListFindStrided({StrideBase}, [], 0, 4, 1)"),
        ("findstrided_empty_src", $"llListFindStrided([], [1], 0, 0, 1)"),
        ("findstrided_missing", $"llListFindStrided({StrideBase}, [9], 0, 4, 1)"),
        // The compare is the same ToString() one through the strided walk, and
        // the vector answers for its own text there too.
        ("findstrided_tostring", $"llListFindStrided({SearchBase}, [1.0], 0, 6, 1)"),
        ("findstrided_vector", $"llListFindStrided({SearchBase}, [<4,5,6>], 3, 6, 1)"),
    };

    /// <summary>The F2.3 script: one llSay line per case, in list order.</summary>
    private static string ListSearchScript()
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in ListSearchCases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + (string)(").Append(expr).Append("));\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>list-search-cases.txt: the case name and expression of every said line, tab separated.</summary>
    private static string ListSearchCasesText()
    {
        var sb = new StringBuilder();
        foreach (var (name, expr) in ListSearchCases)
        {
            sb.Append(name).Append('\t').Append(expr).Append('\n');
        }
        return sb.ToString();
    }
}