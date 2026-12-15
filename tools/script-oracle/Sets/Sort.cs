// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// sort.txt: P4.F2.4's list sort cases (Q357, the ll half): one llSay line per
// case, the case name and the answer rendered by the script's own R function.
// sort.lsl is the script and sort-cases.txt the name and expression of every
// line, from the same list. The Rust compare in
// crates/ferroan-scripting/tests/list_sort.rs replays each case on the Ferroan
// engine and reads the same text back.
//
// Every case calls one of the three ll names the row delivers — llListSort
// (LSLSystemAPI.cs 16159-16188), llSortListStrided (16323-16362) and
// llListSortStrided (21554-21555, which forwards) — and says the whole answer
// list, so the order is the recorded value and not a summary of it. R writes
// the length, then one `|type:value` per element: the type from
// llGetListEntryType (1 an integer, 2 a float, 3 a string, 5 a vector, 6 a
// rotation), an integer as its own text, a float through the exact-text F
// function the vector cases use, a vector and a rotation through V and Q, and a
// string as itself. The three renderings that could differ between the two
// engines are therefore the three that are exact on both: F, V and Q are pure
// LSL arithmetic over the components, and only a string element's text is read
// from the engine, so every case keeps its strings ASCII.
//
// The cases are the plan's (PHASE4-FUNCTIONS-PURE.md, P4.F2.4): a mixed integer
// and string list at stride 1 for ascending 1, 2, 0 and -1; a stride that does
// not divide the length, so the tail is gone; a stride under 1; a stride wider
// than the source.
//
// The strided body is recorded twice from one argument list each: under
// `llListSortStrided`, which the pinned engine declares and can therefore replay,
// and under `llSortListStrided`, the Phlox spelling the engine does not declare.
// The recording then carries the body and the pin's own proof that the two names
// answer the same list (21554-21555), and the Rust compare replays the first and
// checks the two halves agree. Every strided case reads stride_index 1 except the
// four that mean to read 0 — the two `index_zero_ascending_*` and the two
// `stride_*_delegates`, whose whole point is the delegation at 16335 that a
// stride under 1 clamps into — because index 0 delegates to `llListSort` and
// never reaches the comparator; the type-arm cases carry keys whose numeric and
// ordinal orders part company (9, 10, 100 against 10, 100, 9), so an arm that
// fell through to text answers a different list.
//
// Two further groups are what tell this sort apart from another: `sort_equal_keys`
// carries eighteen chunks whose keys are all the same 5, so the partition scan
// permutes elements that compare equal and a stable sort answers the input
// instead, and `sort_forty_equal_keys` carries forty, past twice
// `Array.IntrosortSizeThreshold`, where the parts the first partition leaves are
// partitions in their own right and the permutation reaches below the one level
// eighteen pins; `sort_float_text_scientific` puts a float whose ToString() the
// en-US culture writes in scientific notation against a string that does not
// parse, so the ordinal branch compares the two texts character by character and
// a port that wrote the plain decimal would answer the other order. The strided
// body carries the same pair as `strided_float_text_scientific`, so the text the
// ordinal fall-through at 16355 compares is pinned in that arm and not only in
// `llListSort`'s at 16175-16176.
//
// A third group pins what the numeric branch parses at. `double.TryParse` at
// 16179 is a double parse and 16180 compares two doubles, so
// `sort_width_past_the_significand` alternates 2^25 and 2^25+1 — different
// doubles, the same float — and `sort_nan_key_sorts_first` puts the word NaN,
// which the parse takes back, among two integers where .NET orders it below
// every value. A port that narrowed the parse to the float width, or compared
// with Rust's `partial_cmp` instead of `CompareTo`, answers the other list and
// the recording says so; neither property is reachable from any other case.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class SortSet : RecordingSet
    {
        public override string Name => "sort";

        public override string Record(string revision, bool yengine)
        {
            var source = SortScript(SortCases);
            // A script the pinned compiler refuses never reaches an interpreter, and
            // RunSaidCases can only report that it said nothing. Name the refusal.
            var compiled = PhloxCompiler.Compile(source);
            if (compiled.HasErrors())
            {
                throw new InvalidOperationException("sort.lsl does not compile: " + compiled.Report);
            }
            return RunSaidCases(revision, yengine, "sort", source, SortCases.Length);
        }

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("sort.lsl", SortScript(SortCases)),
                ("sort-replay.lsl", ReplayScript(SortCases)),
                ("sort-cases.txt", CasesText(SortCases)),
            };
    }

    // ── The list sort cases (P4.F2.4, the ll half) ───────────────────────────

    /// <summary>
    /// The script: the exact-text functions, then <c>R</c> and <c>Q</c>, then one
    /// <c>llSay</c> per case in list order — <see cref="ExactScript"/> with the
    /// two list renderers added, because a case's answer is a list and not a
    /// scalar.
    /// </summary>
    private static string SortScript((string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder(ExactText);
        sb.Append(RenderList);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in cases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    /// <summary>
    /// The script the Ferroan compare replays: the same prelude and the same
    /// cases in the same order, minus the <c>_via_phlox</c> ones. The pinned SLua
    /// engine's builtin table declares <c>llListSort</c> and
    /// <c>llListSortStrided</c> but not <c>llSortListStrided</c>
    /// (<c>builtins.txt</c> 295-296 at a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1),
    /// so a script carrying the Phlox spelling is refused whole — the engine
    /// parses the script before it runs any of it, and one undeclared name stops
    /// every case. <c>sort.lsl</c> is what the pin ran; this is what Ferroan can
    /// run, and <c>crates/ferroan-scripting/tests/list_sort.rs</c> asserts that
    /// dropping the <c>_via_phlox</c> lines from <c>sort.lsl</c> leaves exactly
    /// this text, so the replay cannot drift from the recording.
    /// </summary>
    private static string ReplayScript((string Name, string Expr)[] cases)
        => SortScript(cases.Where(c => !c.Name.EndsWith("_via_phlox", StringComparison.Ordinal)).ToArray());

    /// <summary>
    /// The two renderers <see cref="ExactText"/> does not carry: <c>R</c> for a
    /// list and <c>Q</c> for a rotation. <c>R</c> reads an element's type with
    /// <c>llGetListEntryType</c> and renders it by the exact form, so a float, a
    /// vector and a rotation are compared bit for bit and not at the six digits
    /// <c>llList2String</c> would give.
    /// </summary>
    private const string RenderList =
        "string Q(rotation q)\n{\n"
        // The LSL rotation scalar is `.s`, not `.w`: the pin's codegen maps `s` to
        // component 3 (`Compiler/GenVisitor.cs` 146-156) and its runtime reads
        // `q.W` for it (`VM/Interpreter.Actions.cs` 1628-1639), and a `.w`
        // subscript is an `Invalid subscript` at codegen. (Q357)
        + "    return \"<\" + F(q.x) + \",\" + F(q.y) + \",\" + F(q.z) + \",\" + F(q.s) + \">\";\n}\n\n"
        + "string R(list l)\n{\n"
        + "    integer n = llGetListLength(l);\n"
        + "    string s = (string)n;\n"
        // The pin's grammar rejects `for (integer i = 0; ...)`: the initializer wants
        // an expression, not a declaration — so the counter and the type are declared
        // at the top and the walk is a `while`, the shape every recorded script uses.
        + "    integer i = 0;\n"
        + "    integer t = 0;\n"
        + "    while (i < n)\n"
        + "    {\n"
        + "        t = llGetListEntryType(l, i);\n"
        + "        s = s + \"|\" + (string)t + \":\";\n"
        + "        if (t == 1) s = s + (string)llList2Integer(l, i);\n"
        + "        else if (t == 2) s = s + F(llList2Float(l, i));\n"
        + "        else if (t == 5) s = s + V(llList2Vector(l, i));\n"
        + "        else if (t == 6) s = s + Q(llList2Rot(l, i));\n"
        + "        else s = s + llList2String(l, i);\n"
        + "        i = i + 1;\n"
        + "    }\n"
        + "    return s;\n}\n\n";

    /// <summary>
    /// Eighteen chunks whose keys are all the same integer, each carrying a
    /// different payload in its second element: the input a stable sort answers
    /// unchanged and the partition scan permutes. Eighteen is one past
    /// <c>Array.IntrosortSizeThreshold</c>, so the chunk list takes a pivot
    /// rather than stopping at insertion sort.
    /// </summary>
    private static string EqualKeyChunks(int chunks)
    {
        var parts = new List<string>(chunks);
        for (int i = 0; i < chunks; i++)
        {
            parts.Add("5,\"p" + i.ToString(CultureInfo.InvariantCulture) + "\"");
        }
        return "[" + string.Join(",", parts) + "]";
    }

    private static readonly (string Name, string Expr)[] SortListCases =
    {

        // ── llListSort: the guards and the stride (16161-16165) ──────────────
        ("sort_empty", "R(llListSort([], 1, 1))"),
        ("sort_one", "R(llListSort([7], 1, 1))"),
        ("sort_stride_zero_is_one", "R(llListSort([3,1,2], 0, 1))"),
        ("sort_stride_negative_is_one", "R(llListSort([3,1,2], -3, 1))"),
        ("sort_stride_wider_than_source", "R(llListSort([1,2,3], 7, 1))"),

        // ── llListSort: the direction (16180, 16181) ────────────────────────
        // Any non-zero ascending ascends, 2 and -1 included; only 0 descends.
        ("sort_ints_ascending_1", "R(llListSort([3,1,2], 1, 1))"),
        ("sort_ints_ascending_2", "R(llListSort([3,1,2], 1, 2))"),
        ("sort_ints_ascending_negative", "R(llListSort([3,1,2], 1, -1))"),
        ("sort_ints_descending_0", "R(llListSort([3,1,2], 1, 0))"),

        // ── llListSort: the two comparator branches (16175-16182) ───────────
        // A mixed integer and string list: "1" and "2" parse and compare as
        // numbers, "a" and "b" do not and compare ordinally.
        ("sort_mixed_ascending_1", "R(llListSort([1,\"a\",2,\"b\",3], 1, 1))"),
        ("sort_mixed_ascending_2", "R(llListSort([1,\"a\",2,\"b\",3], 1, 2))"),
        ("sort_mixed_descending", "R(llListSort([1,\"a\",2,\"b\",3], 1, 0))"),
        // The numeric branch on text that is not an integer: "10" above "9"
        // where an ordinal compare would answer below, and the en-US grouping
        // comma, which double.TryParse takes and Rust's parse does not.
        ("sort_numeric_strings", "R(llListSort([\"10\",\"9\",\"100\",\"1\"], 1, 1))"),
        ("sort_grouped_number", "R(llListSort([\"1,000\",\"999\",\"abc\",\"10\"], 1, 1))"),
        // The ordinal branch alone, and case-sensitively: 'G' is above 'Z' and
        // below 'a' in the code units.
        ("sort_words_ordinal", "R(llListSort([\"beta\",\"alpha\",\"Gamma\",\"Alpha\"], 1, 1))"),
        // Floats and integers in one list: every key parses, so the numeric
        // branch decides and the two widths compare as doubles.
        ("sort_floats_and_ints", "R(llListSort([2.5,1,0.5,3,-1.5], 1, 1))"),
        // The float whose ToString() the culture writes in scientific notation,
        // against a string that does not parse: the ordinal branch compares
        // "1E-05" with "0x", and the plain decimal "0.00001" would answer the
        // other order.
        ("sort_float_text_scientific", "R(llListSort([(float)\"0.00001\",\"0x\"], 1, 1))"),
        ("sort_float_text_scientific_reversed", "R(llListSort([\"0x\",(float)\"0.00001\"], 1, 1))"),
        // The same float against a string that does parse, so the numeric branch
        // decides and the two texts never meet.
        ("sort_float_text_parses_both", "R(llListSort([(float)\"0.00001\",\"1E-05\"], 1, 1))"),

        // ── llListSort: the stride and the dropped tail (16163, 16184-16187) ─
        ("sort_pairs_ascending", "R(llListSort([3,\"c\",1,\"a\",2,\"b\"], 2, 1))"),
        ("sort_pairs_descending", "R(llListSort([3,\"c\",1,\"a\",2,\"b\"], 2, 0))"),
        ("sort_ragged_tail_dropped", "R(llListSort([7,3,9,1,5,2,8], 2, 1))"),
        ("sort_ragged_tail_kept_when_stride_is_one", "R(llListSort([7,3,9,1,5,2,8], 1, 1))"),

        // ── llListSort: the instability (16173) ──────────────────────────────
        // Eighteen equal keys with a payload behind each: the partition scan
        // permutes them and a stable sort would not.
        ("sort_equal_keys", "R(llListSort(" + EqualKeyChunks(18) + ", 2, 1))"),
        // The same eighteen chunks descending, which negates every comparison
        // and so answers the same permutation.
        ("sort_equal_keys_descending", "R(llListSort(" + EqualKeyChunks(18) + ", 2, 0))"),
        // Sixteen chunks are the threshold: at sixteen the partition stops at
        // insertion sort, which never moves an equal element, so this one
        // answers the input and the eighteen above do not.
        ("sort_sixteen_equal_keys", "R(llListSort(" + EqualKeyChunks(16) + ", 2, 1))"),
        // Forty chunks, the size the tenth review pass asked for and the one the
        // recording had not reached. Eighteen is one above the threshold and its
        // two parts fall to insertion sort, so it pins the pivot and the scan at
        // a single level; forty is past twice the threshold, so the parts its
        // first partition leaves are partitions in their own right and the
        // permutation reaches below that level. The descending twin negates every
        // comparison, and on equal keys negation is Equal, so the two answer the
        // same permutation — which is the point of keeping the pair, and it is
        // the same claim the eighteen above make at one level less.
        ("sort_forty_equal_keys", "R(llListSort(" + EqualKeyChunks(40) + ", 2, 1))"),
        ("sort_forty_equal_keys_descending", "R(llListSort(" + EqualKeyChunks(40) + ", 2, 0))"),
        // Numeric-string keys against a key that does not parse, so the two
        // branches meet on one list: 9 and 10 compare in the numeric branch,
        // where an ordinal compare would answer 10 below 9, and both compare
        // ordinally against "abc", where '9' and '1' are below 'a'. The three
        // relations are consistent (9 < 10 < abc), so this is no cyclic
        // comparator and the introsort answers a sorted list; what the case
        // records is which branch decided each pair, and the descending one the
        // direction. (Q357: named sort_nontransitive at the first recording,
        // which the relations do not support.)
        ("sort_branch_mix", "R(llListSort([\"10\",\"9\",\"abc\",\"10\",\"9\",\"abc\",\"10\",\"9\",\"abc\",\"10\",\"9\",\"abc\",\"10\",\"9\",\"abc\",\"10\",\"9\",\"abc\"], 1, 1))"),
        ("sort_branch_mix_descending", "R(llListSort([\"10\",\"9\",\"abc\",\"10\",\"9\",\"abc\",\"10\",\"9\",\"abc\",\"10\",\"9\",\"abc\",\"10\",\"9\",\"abc\",\"10\",\"9\",\"abc\"], 1, 0))"),

        // ── llListSort: the width of the numeric branch (16179-16180) ────────
        // The comparator parses each key with `double.TryParse` and answers
        // `da.CompareTo(db)`, so a key whose digits need more than f32's 24-bit
        // significand must not be narrowed before it compares. Eighteen chunks
        // alternate 2^25 and 2^25+1: as doubles every 33554432 is below every
        // 33554433 and the answer is the nine of one then the nine of the other,
        // while as floats all eighteen are the same value, every comparison
        // answers Equal, and the sort hands back a permutation of the input. A
        // port that narrowed the parse to the float width answers the other
        // list, and the recording is what says which one the pin answers.
        ("sort_width_past_the_significand", "R(llListSort([\"33554433\",\"33554432\",\"33554433\",\"33554432\",\"33554433\",\"33554432\",\"33554433\",\"33554432\",\"33554433\",\"33554432\",\"33554433\",\"33554432\",\"33554433\",\"33554432\",\"33554433\",\"33554432\",\"33554433\",\"33554432\"], 1, 1))"),
        // `double.TryParse` takes the word NaN back, and .NET orders NaN below
        // every value and equal to itself, so a NaN key sorts first. A port that
        // compared with Rust's `partial_cmp` would answer None for a NaN pair and,
        // falling back to Equal, would leave the integers where the input put
        // them; the recording is what says the pin does not.
        ("sort_nan_key_sorts_first", "R(llListSort([\"5\",\"NaN\",\"3\",\"NaN\"], 1, 1))"),
    };

    // ── The strided body (16323-16362) ───────────────────────────────────────
    // The pinned engine's builtin table declares `llListSort` and
    // `llListSortStrided` but not `llSortListStrided` (`builtins.txt` 295-296 of
    // the pinned SLua tree at a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1), so a
    // script calling the Phlox spelling does not parse on it: the name is
    // undeclared and the whole script is refused. The body is therefore recorded
    // under the SL spelling, which both engines declare, and every case is
    // recorded a second time under the Phlox spelling so the pin itself proves
    // the two answer the same list (21554-21555).
    // crates/ferroan-scripting/tests/list_sort.rs replays the SL half on the
    // Ferroan engine and checks the two halves recorded the same answer.
    //
    // No case here reads index 0 except the four that mean to: index 0 delegates
    // to `llListSort` (16335), so a case at index 0 never reaches the comparator
    // below. (Q357: the first recording had six of them there, which is why its
    // type-arm cases proved nothing about the arms.)
    private static readonly (string Name, string Args)[] StridedCases =
    {
        // A length that is not a whole number of strides comes back unchanged.
        ("ragged_length_unchanged", "[1,2,3,4,5], 2, 1, 1"),
        // The two index guards: an index at the stride, and one past a negative
        // stride. Both answer the empty list.
        ("index_at_the_stride", "[1,2,3,4,5,6], 3, 3, 1"),
        ("index_past_negative_stride", "[1,2,3,4,5,6], 3, -4, 1"),
        // The stride clamp (16327), which runs before both guards above and is
        // what makes index 0 delegate rather than answer the empty list: clamped
        // to 1, index 0 passes the `>= stride` test at 16333 and reaches 16335,
        // while an unclamped stride of 0 fails it at once. A negative index counts
        // from the clamped stride, so -1 becomes 0 and delegates too. Without the
        // clamp both cases answer `0|` instead of the sorted source.
        ("stride_zero_delegates", "[3,1,2], 0, 0, 1"),
        ("stride_negative_delegates", "[3,1,2], -3, -1, 1"),
        // -1 of a stride of 2 is index 1, the payload of each group: the keys "c",
        // "b", "a" sort to "a", "b", "c" and the answer is 1,"a",3,"b",2,"c". A
        // port that clamped the index to 0 would delegate to llListSort, which
        // reads the leading 2, 3, 1 and answers 1,"a",2,"c",3,"b"; one that
        // skipped the += stride would answer the empty list. The leading integers
        // are not in order on purpose, so the readings cannot coincide.
        ("index_negative_counts_from_the_end", "[2,\"c\",3,\"b\",1,\"a\"], 2, -1, 1"),
        // Index 0 delegates, so ascending 2 ascends and 0 descends here.
        ("index_zero_ascending_2", "[3,\"c\",1,\"a\",2,\"b\"], 2, 0, 2"),
        ("index_zero_ascending_0", "[3,\"c\",1,\"a\",2,\"b\"], 2, 0, 0"),
        // The direction at a non-zero index (16356): only ascending == 1 ascends,
        // and 2, 0 and -1 all negate the comparison. The keys are the strings "c",
        // "a", "b", which take the ordinal fall-through.
        ("ascending_1", "[3,\"c\",1,\"a\",2,\"b\"], 2, 1, 1"),
        ("ascending_2", "[3,\"c\",1,\"a\",2,\"b\"], 2, 1, 2"),
        ("ascending_0", "[3,\"c\",1,\"a\",2,\"b\"], 2, 1, 0"),
        ("ascending_negative", "[3,\"c\",1,\"a\",2,\"b\"], 2, 1, -1"),
        // The type arms (16352-16355). Two integers compare as integers — 9, 10,
        // 100 — where an ordinal compare of their text would answer 10, 100, 9
        // because '1' is below '9'. This is also what settles how Phlox boxes an
        // LSL integer: `va is int` fires only for an `int`, and a `long` would
        // fall through to the ordinal text.
        ("ints_by_value", "[\"x\",10,\"y\",9,\"z\",100], 2, 1, 1"),
        // Two floats compare as floats — 2.5, 9.5, 10.5 — where an ordinal compare
        // would answer 10.5, 2.5, 9.5.
        ("floats_by_value", "[\"a\",10.5,\"b\",9.5,\"c\",2.5], 2, 1, 1"),
        // A float key against an int key meets neither arm — 16352 wants two ints
        // and 16353 two floats — and falls to the ordinal text, so "1.5" is below
        // "10" and "10" is below "2.5": the answer is "r",1.5,"q",10,"p",2.5. A
        // port that compared any two numbers numerically answers "r",1.5,"p",2.5,
        // "q",10 instead.
        ("float_and_int", "[\"p\",2.5,\"q\",10,\"r\",1.5], 2, 1, 1"),
        // The same fall-through on a float whose en-US ToString() is scientific,
        // which is what tells the two float renderings apart in *this* arm rather
        // than only in llListSort's. The keys are 1e-05, "0x" and 1.5: the first
        // and the last meet the float arm only against each other, and each meets
        // "0x" ordinally, so "1E-05" is above "0x" ('1' is above '0') and below
        // "1.5" ('.' U+002E is below 'E' U+0045) — the recorded order is "q","0x",
        // "p",1e-05,"r",1.5. A port that wrote the six fractional digits
        // GetLSLStringItem uses for a cast would have "0.000010" below "0x" and
        // would answer "p",1e-05,"q","0x","r",1.5, the input order.
        ("float_text_scientific", "[\"p\",(float)\"0.00001\",\"q\",\"0x\",\"r\",1.5], 2, 1, 1"),
        // A vector key takes the same fall-through, on OpenMetaverse's ToString().
        // The first components are 10, 2 and 1, so the ordinal text and a numeric
        // first component part company: '<' then '1' then ',' (U+002C) puts
        // "<1, 0, 0>" below "<10, 0, 0>", whose next unit is '0' (U+0030), and '1'
        // is below '2' puts that below "<2, 0, 0>" — the recorded order is 3, 1, 2.
        // A port that compared components numerically answers 3, 2, 1.
        ("vector_keys", "[1,<10,0,0>,2,<2,0,0>,3,<1,0,0>], 2, 1, 1"),
        ("vector_keys_descending", "[1,<10,0,0>,2,<2,0,0>,3,<1,0,0>], 2, 1, 0"),
        // A rotation key, the same fall-through at four components, where the
        // scalar decides and the closing bracket decides against the longer
        // number: "<0, 0, 0, 1>" and "<0, 0, 0, 10>" share a prefix, then '>'
        // (U+003E) meets '0' (U+0030), so the ten comes first — the recorded order
        // is 1, 3, 2, where a numeric scalar answers 3, 2, 1.
        ("rotation_keys", "[1,<0,0,0,10>,2,<0,0,0,2>,3,<0,0,0,1>], 2, 1, 1"),
    };

    private static readonly (string Name, string Expr)[] SortCases = BuildSortCases();

    /// <summary>
    /// The whole case list: the <c>llListSort</c> cases, then each strided body
    /// case twice — once under the SL spelling the pinned engine declares and
    /// once under the Phlox spelling — from one argument list each, so the two
    /// cannot drift apart.
    /// </summary>
    private static (string Name, string Expr)[] BuildSortCases()
    {
        var cases = new List<(string Name, string Expr)>(SortListCases);
        foreach (var (name, args) in StridedCases)
        {
            cases.Add(("strided_" + name, "R(llListSortStrided(" + args + "))"));
            cases.Add(("strided_" + name + "_via_phlox", "R(llSortListStrided(" + args + "))"));
        }
        return cases.ToArray();
    }
}
