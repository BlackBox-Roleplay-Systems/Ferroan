// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// listtext.txt: P4.F2.5's (Q359) list text. The verdict run rez's
// listtext.lsl — the script the Rust consumer
// (crates/ferroan-scripting/tests/listtext_oracle.rs) runs on the Ferroan
// engine as well — and takes its one llSay on channel 0: the eleven
// deterministic lines. The csv. and dump.mixed lines are the joined
// element texts: an int as its decimal text, the float and the vector at
// the six digits GetLSLStringItem writes; the two empty-list lines are the
// empty string, so they end at the space after the label. The list lines
// are the length and then each element as its entry type (3, a string)
// and its text, so the element types stay strings and the order is exact.
//
// The recording's lines: `pin` the revision, `engine` the engine name,
// `script` the SHA-256 of listtext.lsl, then one `verdict` line per
// expected verdict. The tool checks every say line against
// ExpectedListTextVerdicts and stops the run on any disagreement.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ListTextSet : RecordingSet
    {
        public override string Name => "listtext";

        public override string Record(string revision, bool yengine) => RunListText(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("listtext.lsl", ListTextScript),
            };
    }

    // ── List text (P4.F2.5) ──────────────────────────────────────────────────

    /// <summary>
    /// The list text run. The verdict script says the eleven deterministic
    /// lines in one say on channel 0, and every line is checked against
    /// <see cref="ExpectedListTextVerdicts"/>; a run that disagrees is a
    /// finding, not a recording. The Rust consumer runs the same source on the
    /// Ferroan engine and compares every line.
    /// </summary>
    private static string RunListText(string revision, bool yengine)
    {
        // A source that does not compile is a finding about this row's script
        // itself, and the probe answers it in a second instead of a harness
        // run.
        string compile = CompileProbe(ListTextScript);
        if (compile != "compiled")
            throw new InvalidOperationException("the list text script does not compile: " + compile);

        using (var h = new SchedulerHarness(withYEngine: yengine))
        {
            RequireEngines(h, yengine);
            UUID item = h.RezScript(ListTextScript);
            var tap = new EventTap(h, item);
            // A compile that fails answers here at once, in the editor's form,
            // instead of a pump that never sees the script start.
            tap.PumpFor(TimeSpan.FromMilliseconds(300));
            string compileErrors = CompileErrors(h, item);
            if (compileErrors.Length > 0)
                throw new InvalidOperationException("the list text script did not compile: " + compileErrors);
            if (!tap.PumpUntil(() => tap.Finished(SupportedEventList.Events.STATE_ENTRY) && h.Said.Count > 0, Cap))
                throw new InvalidOperationException(
                    "the list text script did not finish state_entry: " + h.Diagnose(item)
                    + ", compile: " + CompileErrors(h, item));
            // A fixed window after it, so a line that comes later is seen too.
            tap.PumpFor(TimeSpan.FromMilliseconds(500));
            if (h.RunStateOf(item) != "Waiting")
                throw new InvalidOperationException("the list text script is " + h.RunStateOf(item) + ": " + h.Diagnose(item));
            var said = h.SaidOn;
            if (said.Count != 1 || said[0].Channel != 0)
                throw new InvalidOperationException(
                    "the list text script said " + said.Count + " chat(s), first on channel "
                    + (said.Count > 0 ? said[0].Channel.ToString() : "none"));

            string[] lines = said[0].Message.Split('\n');
            if (lines.Length != ExpectedListTextVerdicts.Length)
                throw new InvalidOperationException(
                    "the list text script said " + lines.Length + " lines, expected " + ExpectedListTextVerdicts.Length);
            for (int i = 0; i < lines.Length; i++)
            {
                if (lines[i] != ExpectedListTextVerdicts[i])
                    throw new InvalidOperationException(
                        "list text line " + (i + 1) + " is \"" + lines[i] + "\", expected \"" + ExpectedListTextVerdicts[i] + "\"");
            }

            var sb = new StringBuilder();
            Line(sb, "pin " + revision);
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ListTextScript))));
            foreach (string line in lines) Line(sb, "verdict " + line);
            return sb.ToString();
        }
    }

    private const string ListTextScript =
        """
        // Q359 (P4.F2.5): llList2CSV, llCSV2List, llDumpList2String,
        // llParseString2List and llParseStringKeepNulls, recorded on the
        // pin. Every result is one say on channel 0 as "label value"
        // lines; the list results are shown as the length and then each
        // element as its entry type and its text.

        string showList(list l)
        {
            string s = (string)llGetListLength(l);
            integer i = 0;
            for (; i < llGetListLength(l); i = i + 1)
            {
                s = s + " " + (string)llGetListEntryType(l, i) + ":" + llList2String(l, i);
            }
            return s;
        }

        default
        {
            state_entry()
            {
                string verdicts = "";

                // A list of an int, a float and a vector, through
                // llList2CSV and llDumpList2String. The float and the
                // vector are six digits (GetLSLStringItem).
                list mixed = [7, 1.5, <2.5, -3.25, 0>];
                verdicts = verdicts + "csv.mixed " + llList2CSV(mixed) + "\n";
                verdicts = verdicts + "dump.mixed " + llDumpList2String(mixed, "|") + "\n";
                // A null or empty list is "".
                verdicts = verdicts + "csv.empty " + llList2CSV([]) + "\n";
                verdicts = verdicts + "dump.empty " + llDumpList2String([], "|") + "\n";

                // llCSV2List splits on "," and trims each piece; the
                // pieces are strings. An empty source is an empty list.
                verdicts = verdicts + "csv2.empty " + showList(llCSV2List("")) + "\n";
                verdicts = verdicts + "csv2.ab " + showList(llCSV2List("a, b")) + "\n";
                verdicts = verdicts + "csv2.trail " + showList(llCSV2List("a,")) + "\n";

                // "a,,b" with separator ",": the empty token is dropped
                // by llParseString2List and kept by
                // llParseStringKeepNulls.
                verdicts = verdicts + "parse.drop " + showList(llParseString2List("a,,b", [","], [])) + "\n";
                verdicts = verdicts + "parse.keep " + showList(llParseStringKeepNulls("a,,b", [","], [])) + "\n";
                // A spacer that sits between two separators: kept by
                // both, the empty tokens dropped or kept with the rest.
                verdicts = verdicts + "spacer.drop " + showList(llParseString2List("a,-,b", [","], ["-"])) + "\n";
                verdicts = verdicts + "spacer.keep " + showList(llParseStringKeepNulls("a,-,b", [","], ["-"]));

                llSay(0, verdicts);
            }
        }
        """;

    // The eleven deterministic verdict lines the list text script must say, in
    // order. The csv and dump lines are the joined element texts — the int as
    // its decimal text, the float and the vector at six digits — and the two
    // empty-list lines are the empty string, so they end at the space after
    // the label. The list lines are the length and then each element as its
    // entry type (3 is a string) and its text. A run that disagrees is a
    // finding, not a recording.
    private static readonly string[] ExpectedListTextVerdicts =
    {
        "csv.mixed 7, 1.500000, <2.500000, -3.250000, 0.000000>",
        "dump.mixed 7|1.500000|<2.500000, -3.250000, 0.000000>",
        "csv.empty ",
        "dump.empty ",
        "csv2.empty 0",
        "csv2.ab 2 3:a 3:b",
        "csv2.trail 2 3:a 3:",
        "parse.drop 2 3:a 3:b",
        "parse.keep 3 3:a 3: 3:b",
        "spacer.drop 3 3:a 3:- 3:b",
        "spacer.keep 5 3:a 3: 3:- 3: 3:b",
    };
}
