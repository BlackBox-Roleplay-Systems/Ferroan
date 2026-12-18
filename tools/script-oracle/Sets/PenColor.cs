// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// pen-color.txt: Q432d's worked example for need 3 — the three
// `osSetPenColor` forms, the float- and vector-argument calls with no scene
// owner, recorded on the pin's Phlox engine (LSLSystemAPI.cs 13918-13928 at
// Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a), one section:
//
// - the colour-name form appends the name as it comes;
// - the two-argument vector form is the pin's delegate to the vector-plus-
//   alpha form with 1.0 (13920), the pin's own test's <1, 0, 0> among them,
//   which answers `PenColor FFFF0000; `;
// - the vector-plus-alpha form packs AARRGGBB, each channel through
//   `Utils.FloatZeroOneToByte` (13926) — a definition the pin's tree does not
//   carry, so the recording pins its behaviour: 0.5 answers `7F` (the
//   truncation of 127.5, not its rounding), and the `thirds` case's 0.3 and
//   0.7 answer the two halves of that question for themselves;
// - the low and high cases pin what the helper does outside [0, 1]: a
//   negative channel and an over-one channel, each at both ends at once.
//
// Every fact is the function's own return value: each case says its result
// beside its name, the queue is 0 everywhere (the draw calls post no script
// event), and the master switch the pin's bodies open with is on by default
// here — the off switch's stop is the ossl set's recording, and the Ferroan
// replay's own gate probes prove the bodies run it.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class PenColorSet : RecordingSet
    {
        public override string Name => "pen-color";

        public override string Record(string revision, bool yengine) => RunPenColor(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] {
                ("pen-color.lsl", PenColorScript),
                ("pen-color-cases.txt", CasesText(PenColorCases)),
            };
    }

    // ── The pinned id of this set, distinct from every other set's ────────────

    // The solo prim the section rezzes into.
    private static readonly UUID PenPrim = new("00000000-0000-0000-0000-0000432d0004");

    // ── The script ──────────────────────────────────────────────────────────

    // The section's cases: the name form, the vector delegate at the pin's
    // own test colour, the truncation-discriminating alpha, and the two
    // ends of the helper's range.
    private static readonly (string Name, string Expr)[] PenColorCases =
    {
        ("name", "osSetPenColor(\"base \", \"Red\")"),
        ("vec", "osSetPenColor(\"v \", <1, 0, 0>)"),
        ("alpha", "osSetPenColor(\"a \", <0.5, 0.25, 0>, 0.5)"),
        ("thirds", "osSetPenColor(\"t \", <0.3, 0.7, 1.0>, 1.0)"),
        ("low", "osSetPenColor(\"\", <-0.5, 0, 0>, -0.2)"),
        ("high", "osSetPenColor(\"\", <2, 1, 0>, 1.5)"),
    };

    private static string PenColorScript => PenColorBuild(PenColorCases);

    private static string PenColorBuild((string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        foreach (var (name, expr) in cases)
        {
            sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
        }
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    // ── The run ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The one section: the solo prim with the script rezzed into it, pumped
    /// until every case said and the script waits, and the said lines and the
    /// queue recorded.
    /// </summary>
    private static string RunPenColor(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        using var h = PenColorHarness(yengine);
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = PenPrim,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        var script = PenColorScript;
        // The compiler's own verdict first: a script that does not compile
        // never reaches an interpreter, and the loader drops the load to the
        // engine's log, which the run cannot see, so the run says it here.
        var compiler = PhloxCompiler.Compile(script);
        Require(!compiler.HasErrors(), $"the pen-color script does not compile: {compiler.Report}");
        // The rez resolves the script's host through the scene's own lookup
        // (PhloxEngine.cs 807), so the part must be live before the script
        // goes in.
        Require(h.Scene.GetSceneObjectPart(part.LocalId) != null,
            "the scene does not resolve the part before the rez");
        UUID item = h.RezScriptInto(part, script);
        Require(part.Inventory.GetInventoryItem(item) != null,
            "the script item is not in the part's inventory after the rez");
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(
                () => h.SaidOn.Count(s => s.Channel == 0) >= PenColorCases.Length && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException("the pen-color script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the pen-color script is " + h.RunStateOf(item));
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != PenColorCases.Length)
            throw new InvalidOperationException($"the pen-color run said {said} channel-0 lines, not {PenColorCases.Length}");
        int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (errors != 0)
            throw new InvalidOperationException($"the pen-color run shouted {errors} times, not none");

        Line(sb, "section forms");
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        foreach (var (channel, message) in h.SaidOn.ToList())
        {
            if (channel != 0)
                throw new InvalidOperationException("the pen-color script said on channel " + channel);
            Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
        return sb.ToString();
    }

    /// <summary>
    /// The harness for the pen-color section: the chat throttle's config the
    /// said runs use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness PenColorHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }
}