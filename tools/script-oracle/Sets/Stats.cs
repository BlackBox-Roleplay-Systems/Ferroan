// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// stats.txt: P4.F2.4b's (Q358) list statistics and randomize. The verdict
// run rez's stats.lsl — the script the Rust consumer
// (crates/ferroan-scripting/tests/stats_oracle.rs) runs on the Ferroan
// engine as well — and takes its one llSay on channel 0: the thirty-six
// deterministic lines, one verdict per line. The seventeen `stat.` lines are
// the six-digit text of the llListStatistics float results: the operations
// LIST_STAT_RANGE through LIST_STAT_GEOMETRIC_MEAN, the harmonic mean as
// operation 100 (the engine's builtins carry no LIST_STAT_HARMONIC_MEAN
// name, so the script spells the value), an unknown operation, a
// one-element STD_DEV, a negative product (NaN), the string "3" counted,
// the string "1,000" counted as 1000 and the string that does not parse
// skipped. The key line is the sum of [(key)"3", 1], 4, because Phlox
// stores a key in a list as its string (LSLSystemAPI.cs 16126-16129) and
// Convert.ToDouble parses it. The sixteen `sort.` lines anchor the pin's
// deterministic List<double>.Sort(): the llAtan2 of the MIN, RANGE, MEDIAN
// and MAX over the "0"/"-0"/"nan" element lists prints the zero orders as
// 3.141593 / -3.141593 and the NaN orders as NaN and 2.000000, and the
// past-threshold lists — a twenty-element zigzag, an eighteen-element list
// with a NaN and both zeros, and one more whose MIN is one of the two zeros
// — run past the runtime's 16-element introsort threshold, where the pin's
// partition puts -0 first where the input carries +0 first and any stable
// sort keeps it. The two `rand.` lines carry the entry type, the length, and
// whether the chunks came back in order (a stride that does not divide) or
// as a permutation of them (a stride that divides), which holds for every
// seed. No random value is recorded; the row compares the type and the
// length, not the permutation.
//
// The recording's lines: `pin` the revision, `engine` the engine name,
// `script` the SHA-256 of stats.lsl, then one `verdict` line per expected
// verdict. The tool checks every say line against ExpectedStatsVerdicts and
// stops the run on any disagreement.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class StatsSet : RecordingSet
    {
        public override string Name => "stats";

        public override string Record(string revision, bool yengine) => RunStats(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("stats.lsl", StatsScript),
            };
    }

    // ── List statistics and randomize (P4.F2.4b) ─────────────────────────────

    /// <summary>
    /// The statistics run. The verdict script says the thirty-six
    /// deterministic lines in one say on channel 0, and every line is checked
    /// against <see cref="ExpectedStatsVerdicts"/>; a run that disagrees is a
    /// finding, not a recording. The sort-order anchors are deterministic too:
    /// the pin's List<double>.Sort() is a fixed algorithm, and llAtan2 prints
    /// the sign of its zero orders. So is the key line: a key in a list is its
    /// string (LSLSystemAPI.cs 16126-16129), so Convert.ToDouble parses it. The randomize lines compare the entry type
    /// and the length and say whether the chunks came back in order or as a
    /// permutation of them, which holds for every seed; the order a seed gives
    /// is not recorded, and neither is any random value. The Rust consumer
    /// runs the same source on the Ferroan engine and compares every line.
    /// </summary>
    private static string RunStats(string revision, bool yengine)
    {
        // A source that does not compile is a finding about this row's script
        // itself, and the probe answers it in a second instead of a harness
        // run.
        string compile = CompileProbe(StatsScript);
        if (compile != "compiled")
            throw new InvalidOperationException("the stats script does not compile: " + compile);

        using (var h = new SchedulerHarness(withYEngine: yengine))
        {
            RequireEngines(h, yengine);
            UUID item = h.RezScript(StatsScript);
            var tap = new EventTap(h, item);
            // A compile that fails answers here at once, in the editor's form,
            // instead of a pump that never sees the script start.
            tap.PumpFor(TimeSpan.FromMilliseconds(300));
            string compileErrors = CompileErrors(h, item);
            if (compileErrors.Length > 0)
                throw new InvalidOperationException("the stats script did not compile: " + compileErrors);
            if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY) && h.Said.Count > 0, Cap))
                throw new InvalidOperationException(
                    "the stats script did not finish state_entry: " + h.Diagnose(item)
                    + ", compile: " + CompileErrors(h, item));
            // A fixed window after it, so a line that comes later is seen too.
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            if (h.RunStateOf(item) != "Waiting")
                throw new InvalidOperationException("the stats script is " + h.RunStateOf(item) + ": " + h.Diagnose(item));
            var said = h.SaidOn;
            if (said.Count != 1 || said[0].Channel != 0)
                throw new InvalidOperationException(
                    "the stats script said " + said.Count + " chat(s), first on channel "
                    + (said.Count > 0 ? said[0].Channel.ToString() : "none"));

            string[] lines = said[0].Message.Split('\n');
            if (lines.Length != ExpectedStatsVerdicts.Length)
                throw new InvalidOperationException(
                    "the stats script said " + lines.Length + " lines, expected " + ExpectedStatsVerdicts.Length);
            for (int i = 0; i < lines.Length; i++)
            {
                if (lines[i] != ExpectedStatsVerdicts[i])
                    throw new InvalidOperationException(
                        "stats line " + (i + 1) + " is \"" + lines[i] + "\", expected \"" + ExpectedStatsVerdicts[i] + "\"");
            }

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(StatsScript))));
            foreach (string line in lines) Line(sb, "verdict " + line);
            return sb.ToString();
        }
    }

    private const string StatsScript =
        """
        // Q358 (P4.F2.4b): llListStatistics and llListRandomize, recorded on
        // the pin. Every result is one say on channel 0 as "label value"
        // lines; the statistics values are the six-digit text of the float.

        default
        {
            state_entry()
            {
                string verdicts = "";

                // The statistics list: four ints and a float, all positive,
                // so the geometric mean has a positive product. Sorted it is
                // [1, 1.5, 2, 3, 4].
                list stats = [3, 1, 4, 1.5, 2];
                verdicts = verdicts + "stat.range " + (string)llListStatistics(LIST_STAT_RANGE, stats) + "\n";
                verdicts = verdicts + "stat.min " + (string)llListStatistics(LIST_STAT_MIN, stats) + "\n";
                verdicts = verdicts + "stat.max " + (string)llListStatistics(LIST_STAT_MAX, stats) + "\n";
                verdicts = verdicts + "stat.mean " + (string)llListStatistics(LIST_STAT_MEAN, stats) + "\n";
                verdicts = verdicts + "stat.median " + (string)llListStatistics(LIST_STAT_MEDIAN, stats) + "\n";
                verdicts = verdicts + "stat.stddev " + (string)llListStatistics(LIST_STAT_STD_DEV, stats) + "\n";
                verdicts = verdicts + "stat.sum " + (string)llListStatistics(LIST_STAT_SUM, stats) + "\n";
                verdicts = verdicts + "stat.sumsquares " + (string)llListStatistics(LIST_STAT_SUM_SQUARES, stats) + "\n";
                verdicts = verdicts + "stat.numcount " + (string)llListStatistics(LIST_STAT_NUM_COUNT, stats) + "\n";
                verdicts = verdicts + "stat.geomean " + (string)llListStatistics(LIST_STAT_GEOMETRIC_MEAN, stats) + "\n";
                // LIST_STAT_HARMONIC_MEAN compiles to 100 (DefaultConstants.cs
                // 577-587); the engine's builtins carry no name for it, so
                // the value is spelled here. Operation 10 would be unknown.
                verdicts = verdicts + "stat.harmonic " + (string)llListStatistics(100, stats) + "\n";
                verdicts = verdicts + "stat.unknown " + (string)llListStatistics(42, stats) + "\n";
                verdicts = verdicts + "stat.stddevone " + (string)llListStatistics(LIST_STAT_STD_DEV, [7]) + "\n";
                // A negative product: Math.Log of it is NaN, and the mean
                // stays NaN.
                verdicts = verdicts + "stat.geoneg " + (string)llListStatistics(LIST_STAT_GEOMETRIC_MEAN, [-2, 3]) + "\n";
                // The string "3" is counted, so the mean of [1, "3"] is 2.
                verdicts = verdicts + "stat.stringthree " + (string)llListStatistics(LIST_STAT_MEAN, [1, "3"]) + "\n";
                // "1,000" parses under the harness culture and counts as 1000.
                verdicts = verdicts + "stat.thousands " + (string)llListStatistics(LIST_STAT_SUM, ["1,000"]) + "\n";
                // "abc" does not parse; the catch drops it and the sum is 2.
                verdicts = verdicts + "stat.unparsable " + (string)llListStatistics(LIST_STAT_SUM, ["abc", 2]);
                // Phlox stores a key in a list as its string (LSLSystemAPI.cs
                // 16126-16129), so Convert.ToDouble parses (key)"3" like the
                // string it is and the sum is 4.
                verdicts = verdicts + "\n" + "key.sum " + (string)llListStatistics(LIST_STAT_SUM, [(key)"3", 1]);
                // The pin's sort is deterministic and orders the two zeros
                // itself: ["0","-0"] sorts as [+0,-0], so its MIN is +0 and
                // its RANGE is -0, and ["0","-0",-1] sorts as [-1,-0,+0].
                // llAtan2(x, -1.0) prints a zero's sign as 3.141593 /
                // -3.141593, past the engine's negative-zero (string) cast
                // gap (docs/found/Q358.md), so the recording sees the order
                // the port of List<double>.Sort() must reproduce.
                verdicts = verdicts + "\n" + "sort.zero.min " + (string)llAtan2(llListStatistics(LIST_STAT_MIN, ["0", "-0"]), -1.0);
                verdicts = verdicts + "\n" + "sort.zero.range " + (string)llAtan2(llListStatistics(LIST_STAT_RANGE, ["0", "-0"]), -1.0);
                verdicts = verdicts + "\n" + "sort.zero.median " + (string)llAtan2(llListStatistics(LIST_STAT_MEDIAN, ["0", "-0", 1]), -1.0);
                verdicts = verdicts + "\n" + "sort.neg.median " + (string)llAtan2(llListStatistics(LIST_STAT_MEDIAN, ["0", "-0", -1]), -1.0);
                verdicts = verdicts + "\n" + "sort.neg.max " + (string)llAtan2(llListStatistics(LIST_STAT_MAX, ["0", "-0", -1]), -1.0);
                // A NaN element sorts first, ahead of -Infinity, by the
                // runtime's NaN pre-pass: the MIN of ["nan", 2] is NaN, the
                // MAX of ["nan", 2, 3] is 3, and the MEDIAN of ["2","nan",
                // "3"] is 2 — the pre-pass moves the NaN out of the middle,
                // which a raw sort of the un-prepassed list would not.
                verdicts = verdicts + "\n" + "sort.nan.min " + (string)llListStatistics(LIST_STAT_MIN, ["nan", 2]);
                verdicts = verdicts + "\n" + "sort.nan.max " + (string)llListStatistics(LIST_STAT_MAX, ["nan", 2, 3]);
                verdicts = verdicts + "\n" + "sort.nan.median " + (string)llListStatistics(LIST_STAT_MEDIAN, ["2", "nan", "3"]);
                // Past the runtime's 16-element introsort threshold, where the
                // partition path runs instead of the small-case networks:
                // median of three, the guarded left and right scans and the
                // final pivot placement, then insertion sort over the
                // partitions. Twenty distinct values in a zigzag, so a
                // partition that scans the wrong way leaves them unsorted and
                // the middle and the end move.
                list big = [20, 1, 19, 2, 18, 3, 17, 4, 16, 5, 15, 6, 14, 7, 13, 8, 12, 9, 11, 10];
                verdicts = verdicts + "\n" + "sort.big.min " + (string)llListStatistics(LIST_STAT_MIN, big);
                verdicts = verdicts + "\n" + "sort.big.range " + (string)llListStatistics(LIST_STAT_RANGE, big);
                verdicts = verdicts + "\n" + "sort.big.median " + (string)llListStatistics(LIST_STAT_MEDIAN, big);
                verdicts = verdicts + "\n" + "sort.big.max " + (string)llListStatistics(LIST_STAT_MAX, big);
                // Eighteen elements with a NaN and both zeros: the pre-pass
                // moves the NaN out and the rest still partitions. These three
                // read the NaN and the two ends; neither zero is one of them.
                list mixed = ["nan", "0", "-0", 17, 3, 19, 2, 16, 4, 18, 1, 15, 5, 13, 6, 11, 7, 9];
                verdicts = verdicts + "\n" + "sort.mixed.min " + (string)llListStatistics(LIST_STAT_MIN, mixed);
                verdicts = verdicts + "\n" + "sort.mixed.median " + (string)llListStatistics(LIST_STAT_MEDIAN, mixed);
                verdicts = verdicts + "\n" + "sort.mixed.max " + (string)llListStatistics(LIST_STAT_MAX, mixed);
                // The partition path's order of the two zeros, past the
                // threshold and past the networks. The input carries "0"
                // before "-0"; the pin's MIN of the sorted list is -0, so
                // llAtan2 prints -3.141593 where the input order — and any
                // stable sort, insertion sort included — prints 3.141593.
                list zeros = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, "0", "-0"];
                verdicts = verdicts + "\n" + "sort.zeros.min " + (string)llAtan2(llListStatistics(LIST_STAT_MIN, zeros), -1.0);

                // A stride that does not divide the length: a copy in the
                // same order (LSLSystemAPI.cs 16193-16194).
                list rs = [10, 20, 30, 40, 50];
                list rd = llListRandomize(rs, 3);
                integer same = 1;
                integer i = 0;
                for (; i < 5; i = i + 1)
                {
                    if (llList2Integer(rd, i) != llList2Integer(rs, i)) same = 0;
                }
                string sv = "diff";
                if (same == 1) sv = "same";
                integer rt = llGetListEntryType(rd, 0);
                string rv = "type" + (string)rt;
                if (rt == 1) rv = "int";
                verdicts = verdicts + "\n" + "rand.nondiv " + rv + " " + (string)llGetListLength(rd) + " " + sv;

                // A stride that divides: the three chunks come back as a
                // permutation of themselves, the type and the length exact.
                // Each chunk counted once is true for every seed.
                list pd = [10, 20, 30, 40, 50, 60];
                list rd2 = llListRandomize(pd, 2);
                integer c0 = 0;
                integer c1 = 0;
                integer c2 = 0;
                integer k = 0;
                for (; k < 3; k = k + 1)
                {
                    integer a = llList2Integer(rd2, 2 * k);
                    integer b = llList2Integer(rd2, 2 * k + 1);
                    if (a == 10 && b == 20) c0 = c0 + 1;
                    else if (a == 30 && b == 40) c1 = c1 + 1;
                    else if (a == 50 && b == 60) c2 = c2 + 1;
                }
                integer perm = 0;
                if (c0 == 1 && c1 == 1 && c2 == 1) perm = 1;
                string pv = "notperm";
                if (perm == 1) pv = "perm";
                integer rt2 = llGetListEntryType(rd2, 0);
                string rv2 = "type" + (string)rt2;
                if (rt2 == 1) rv2 = "int";
                verdicts = verdicts + "\n" + "rand.div " + rv2 + " " + (string)llGetListLength(rd2) + " " + pv;

                llSay(0, verdicts);
            }
        }
        """;

    // The thirty-six deterministic verdict lines the statistics script must
    // say, in order. Every one is fixed. The statistics values are pure
    // arithmetic on the literals, the sort-order anchors included: the pin's
    // List<double>.Sort() is deterministic, so the atan2 of its zero and NaN
    // orders prints the same six-digit text on every run. The key line is
    // fixed too, because a key in a list is its string (LSLSystemAPI.cs
    // 16126-16129). The randomize lines compare the type and the length and
    // say whether the chunks came back in order or as a permutation of them,
    // which holds for every seed. A run that disagrees is a finding, not a
    // recording.
    private static readonly string[] ExpectedStatsVerdicts =
    {
        "stat.range 3.000000",
        "stat.min 1.000000",
        "stat.max 4.000000",
        "stat.mean 2.300000",
        "stat.median 2.000000",
        "stat.stddev 1.204159",
        "stat.sum 11.500000",
        "stat.sumsquares 32.250000",
        "stat.numcount 5.000000",
        "stat.geomean 2.047673",
        "stat.harmonic 1.818182",
        "stat.unknown 0.000000",
        "stat.stddevone 0.000000",
        "stat.geoneg NaN",
        "stat.stringthree 2.000000",
        "stat.thousands 1000.000000",
        "stat.unparsable 2.000000",
        "key.sum 4.000000",
        "sort.zero.min 3.141593",
        "sort.zero.range -3.141593",
        "sort.zero.median -3.141593",
        "sort.neg.median -3.141593",
        "sort.neg.max 3.141593",
        "sort.nan.min NaN",
        "sort.nan.max 3.000000",
        "sort.nan.median 2.000000",
        "sort.big.min 1.000000",
        "sort.big.range 19.000000",
        "sort.big.median 10.500000",
        "sort.big.max 20.000000",
        "sort.mixed.min NaN",
        "sort.mixed.median 6.500000",
        "sort.mixed.max 19.000000",
        "sort.zeros.min -3.141593",
        "rand.nondiv int 5 same",
        "rand.div int 6 perm",
    };
}
