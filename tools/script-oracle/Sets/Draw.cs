// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// draw.txt: Q432d's worked example for need 2 — the draw commands' grammar
// kinds, recorded on the pin's Phlox engine (LSLSystemAPI.cs 13874-13910 at
// Pin10 7dbaf74dd6), two sections:
//
// - line: both `osDrawLine` forms — the five-argument form the widened pure
//   integer cap carries (four integer slots behind the draw list, where the
//   Q432c grammar held two), and the three-argument form told apart by
//   arity — with integer, negative and large arguments, and one case that
//   chains the two forms so the returned list text feeds the next call.
// - polygon: `osDrawPolygon` and `osDrawFilledPolygon`, the two list-taking
//   draw calls — the pure list kind's first runtime walk — with the pin's
//   refusals (mismatched lengths, fewer than three points, both the empty
//   string with no draw list prefix), the element rendering the pin's
//   `GetLSLStringItem` answers and the fixed-six rule's own edges the
//   recording now carries from the pin's engine — the ties in both rounding
//   directions, the signless negative zero, the underflow to all zeros, the
//   huge value's full expansion and the widening's seven-significant-digit
//   trap — the key and text element branches the walk carries across as
//   text, and the vector and rotation elements' fixed-six wrappers.
//
// The draw calls are pure string builders: every fact is the function's own
// return value, which each case says beside its name, so the recording holds
// no state lines — the said bytes are the whole compare. The queue line is 0
// everywhere: the draw calls post no script event. The master switch the
// pin's bodies open with (`OsslCheck()`) is on by default here; the off
// switch's stop is the ossl set's recording, and the Ferroan replay's own
// gate test proves the bodies run it.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class DrawSet : RecordingSet
    {
        public override string Name => "draw";

        public override string Record(string revision, bool yengine) => RunDraw(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] {
                ("draw-line.lsl", DrawLineScript),
                ("draw-line-cases.txt", CasesText(DrawLineCases)),
                ("draw-polygon.lsl", DrawPolygonScript),
                ("draw-polygon-cases.txt", CasesText(DrawPolygonCases)),
            };
    }

    // ── The pinned id of this set, distinct from every other set's ────────────

    // The solo prim every section rezzes into.
    private static readonly UUID DrawPrim = new("00000000-0000-0000-0000-0000432d0003");

    // ── The scripts ──────────────────────────────────────────────────────────

    // The line section's cases: the five-argument form with plain, negative
    // and large integers, the three-argument form on a carried draw list,
    // and the chain of the two.
    private static readonly (string Name, string Expr)[] DrawLineCases =
    {
        ("five", "osDrawLine(\"\", 0, 0, 10, 20)"),
        ("three", "osDrawLine(\"base \", 5, 6)"),
        ("chain", "osDrawLine(osDrawLine(\"\", 1, 2, 3, 4), 5, 6)"),
        ("negative", "osDrawLine(\"\", -12, -34, -56, -78)"),
        ("large", "osDrawLine(\"\", 2147483647, -2147483647, 1000000, 2000000)"),
    };

    // The polygon section's cases: both keywords' happy paths, the two
    // refusals, the float-element rendering and the fixed-six rule's own
    // edges the recording now carries from the pin's engine, the key and
    // text element branches the walk carries across as text, and the vector
    // and rotation wrappers the pin's element getter answers.
    private static readonly (string Name, string Expr)[] DrawPolygonCases =
    {
        ("tri", "osDrawPolygon(\"P \", [0, 10, 20], [0, 10, 0])"),
        ("fill", "osDrawFilledPolygon(\"\", [1, 2, 3, 4], [5, 6, 7, 8])"),
        ("mismatch", "osDrawPolygon(\"D \", [1, 2], [1, 2, 3])"),
        ("short", "osDrawPolygon(\"D \", [1, 2], [1, 2])"),
        ("float", "osDrawPolygon(\"\", [1, 2.5, 3], [0.5, 1, 2])"),
        // The float rule's edges, so the pin's own engine answers them and
        // the recording carries the text: the ties in both rounding
        // directions and both signs, the negative zero the Halcyon rule
        // keeps signless, the underflow to all zeros, the huge value's full
        // expansion, and the widening's seven-significant-digit trap.
        ("tie", "osDrawPolygon(\"\", [1, 0.0078125, 0.0234375], [-0.0078125, 1, 2])"),
        ("negzero", "osDrawPolygon(\"\", [1, -0.0, 3], [0, 1, 2])"),
        ("underflow", "osDrawPolygon(\"\", [1, 0.0000004, 3], [0, 1, 2])"),
        ("huge", "osDrawPolygon(\"\", [1, 1e20, 3], [0, 1, 2])"),
        ("widen", "osDrawPolygon(\"\", [2147483520.0, 1, 2], [0, 1, 2])"),
        ("key", "osDrawPolygon(\"k \", [(key)\"00000000-0000-0000-0000-000000000001\", 2, 3], [1, 2, 3])"),
        ("text", "osDrawPolygon(\"t \", [\"a\", 2, 3], [1, 2, 3])"),
        ("vec", "osDrawPolygon(\"v \", [<1, 2, 3>, 0, 0], [0, 0, 0])"),
        ("rot", "osDrawFilledPolygon(\"r \", [<0, 0, 0, 1>, 1, 2], [3, 4, 5])"),
    };

    private static string DrawLineScript => DrawBuild(DrawLineCases);

    private static string DrawPolygonScript => DrawBuild(DrawPolygonCases);

    private static string DrawBuild((string Name, string Expr)[] cases)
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
    /// The two sections, one solo-prim harness each: the line forms with
    /// their integer range, and the polygon kind with its refusals.
    /// </summary>
    private static string RunDraw(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunDrawSection(sb, "line", yengine, DrawLineScript, DrawLineCases);
        RunDrawSection(sb, "polygon", yengine, DrawPolygonScript, DrawPolygonCases);
        return sb.ToString();
    }

    /// <summary>
    /// A harness for the draw sections: the chat throttle's config the said
    /// runs use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness DrawHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// One section: the solo prim with the section's script rezzed into it,
    /// pumped until every case said and the script waits, and the said lines
    /// and the queue recorded.
    /// </summary>
    private static void RunDrawSection(
        StringBuilder sb, string section, bool yengine, string script, (string Name, string Expr)[] cases)
    {
        using var h = DrawHarness(yengine);
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = DrawPrim,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;

        // The compiler's own verdict first: a script that does not compile
        // never reaches an interpreter, and the loader drops the load to the
        // engine's log, which the run cannot see, so the run says it here.
        var compiler = PhloxCompiler.Compile(script);
        Require(!compiler.HasErrors(), $"the {section} script does not compile: {compiler.Report}");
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
                () => h.SaidOn.Count(s => s.Channel == 0) >= cases.Length && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException("the draw script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the draw script is " + h.RunStateOf(item));
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != cases.Length)
            throw new InvalidOperationException($"the draw run said {said} channel-0 lines, not {cases.Length}");
        int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (errors != 0)
            throw new InvalidOperationException($"the draw run shouted {errors} times, not none");

        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        foreach (var (channel, message) in h.SaidOn.ToList())
        {
            if (channel != 0)
                throw new InvalidOperationException("the draw script said on channel " + channel);
            Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
    }
}