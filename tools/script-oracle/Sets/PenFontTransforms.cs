// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// pen-font-transforms.txt: P4.G16.2's (Q523) recording — the row's twelve
// state commands' own strings, recorded on the pin's Phlox engine
// (LSLSystemAPI.cs 13876-13882, 13912-13916, 13918-13932 at Pin10
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a), four sections:
//
// - transforms: the four transform calls — `osDrawResetTransform`,
//   `osDrawRotationTransform`, `osDrawScaleTransform` and
//   `osDrawTranslationTransform` — with the pin's own test values (90,
//   2,3 and 4,5), the float spellings that tell the two engines apart
//   (a fraction where YEngine's fixed-six rule would answer six decimals,
//   a negative, the scientific switch at exponent nine and the negative
//   zero that keeps its sign), the carried draw list and the chain of all
//   four in the pin's `OsslDrawTests` order. The narrowing to an infinity
//   past the float range is not a case here: the pin's own compiler
//   refuses the `1e300` literal with "Undefined references: Infinity"
//   (`BytecodeGenerator.cs` 338's unresolved-label check), so the line is
//   carried by the Ferroan replay's own probe and the .NET measurement
//   `pen_color_replay.rs` records, and `docs/found/Q523.md` carries the
//   refusal.
// - font: `osSetFontSize` and `osSetFontName` — the integer's range ends
//   and the name riding as itself, spaces and all, with a chain;
// - pen: `osSetPenSize`, the deprecated `osSetPenColour` spelling — which
//   the Phlox body answers without a shout, unlike YEngine's — and
//   `osSetPenCap`, beside the row's three `osSetPenColor` forms: the
//   colour by name and by hex string, the vector form at the pin's own
//   test colour and the vector-plus-alpha form at the truncation that
//   answers `7F` for 0.5;
// - chain: the row's whole chain in one nested expression — reset,
//   rotation, scale, translation, font size, font name, pen size, the
//   colour by name, the colour by vector with alpha, the deprecated
//   spelling and the cap — the pin's `OsslDrawTests.cs` 62-101 command
//   set in its own order, the composed answer the row's pass rule.
//
// Every fact is the function's own return value: each case says its result
// beside its name, the queue is 0 everywhere (the state commands post no
// script event) and the run fails on any debug-channel line, which is what
// pins the deprecated spelling's silence — the Phlox body carries no shout
// (LSLSystemAPI.cs 13930). The master switch the pin's bodies open with is
// on by default here; the off switch's stop is the replay's gate probes.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class PenFontTransformsSet : RecordingSet
    {
        public override string Name => "pen-font-transforms";

        public override string Record(string revision, bool yengine) => RunPenFontTransforms(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] {
                ("pen-font-transforms-transforms.lsl", PenFontTransformsScript(TransformsCases)),
                ("pen-font-transforms-transforms-cases.txt", CasesText(TransformsCases)),
                ("pen-font-transforms-font.lsl", PenFontTransformsScript(FontCases)),
                ("pen-font-transforms-font-cases.txt", CasesText(FontCases)),
                ("pen-font-transforms-pen.lsl", PenFontTransformsScript(PenCases)),
                ("pen-font-transforms-pen-cases.txt", CasesText(PenCases)),
                ("pen-font-transforms-chain.lsl", PenFontTransformsScript(ChainCases)),
                ("pen-font-transforms-chain-cases.txt", CasesText(ChainCases)),
            };
    }

    // ── The pinned id of this set, distinct from every other set's ────────────

    // The solo prim every section rezzes into.
    private static readonly UUID PenFontTransformsPrim = new("00000000-0000-0000-0000-000052300001");

    // ── The scripts ──────────────────────────────────────────────────────────

    // The transforms section's cases: the pin's own test values, the float
    // spellings that tell the two engines' float formats apart, the carried
    // draw list and the chain of all four.
    private static readonly (string Name, string Expr)[] TransformsCases =
    {
        ("reset", "osDrawResetTransform(\"\")"),
        ("reset-carried", "osDrawResetTransform(\"base \")"),
        ("rot-pin", "osDrawRotationTransform(\"\", 90.0)"),
        ("rot-carried", "osDrawRotationTransform(\"r \", 45.0)"),
        ("rot-fraction", "osDrawRotationTransform(\"\", 2.5)"),
        ("rot-negative", "osDrawRotationTransform(\"\", -1.25)"),
        ("rot-scientific", "osDrawRotationTransform(\"\", 1e9)"),
        ("rot-negzero", "osDrawRotationTransform(\"\", -0.0)"),
        ("scale", "osDrawScaleTransform(\"s \", 2.0, 3.0)"),
        ("scale-fraction", "osDrawScaleTransform(\"\", 0.5, 1.25)"),
        ("trans", "osDrawTranslationTransform(\"t \", 4.0, 5.0)"),
        ("trans-negative", "osDrawTranslationTransform(\"\", -2.5, 7.0)"),
        ("chain", "osDrawTranslationTransform(osDrawScaleTransform(osDrawRotationTransform(osDrawResetTransform(\"\"), 90.0), 2.0, 3.0), 4.0, 5.0)"),
    };

    // The font section's cases: the integer's range ends and the name
    // riding as itself, with a chain.
    private static readonly (string Name, string Expr)[] FontCases =
    {
        ("size", "osSetFontSize(\"f \", 24)"),
        ("size-negative", "osSetFontSize(\"\", -1)"),
        ("size-large", "osSetFontSize(\"\", 2147483647)"),
        ("name", "osSetFontName(\"n \", \"Arial\")"),
        ("name-spaced", "osSetFontName(\"\", \"My Font\")"),
        ("chain", "osSetFontName(osSetFontSize(\"\", 12), \"Tahoma\")"),
    };

    // The pen section's cases: the pen size, the deprecated spelling, the
    // cap, and the row's three osSetPenColor forms — the colour by name and
    // by hex string, the vector form at the pin's own test colour and the
    // vector-plus-alpha form at the truncation.
    private static readonly (string Name, string Expr)[] PenCases =
    {
        ("size", "osSetPenSize(\"p \", 3)"),
        ("size-negative", "osSetPenSize(\"\", -2)"),
        ("size-large", "osSetPenSize(\"\", 2147483647)"),
        ("colour-name", "osSetPenColor(\"c \", \"Red\")"),
        ("colour-hex", "osSetPenColor(\"\", \"FFFF0000\")"),
        ("colour-vector", "osSetPenColor(\"v \", <1, 0, 0>)"),
        ("colour-alpha", "osSetPenColor(\"a \", <0.5, 0.25, 0>, 0.5)"),
        ("colour", "osSetPenColour(\"k \", \"Blue\")"),
        ("cap", "osSetPenCap(\"b \", \"both\", \"round\")"),
        ("cap-chain", "osSetPenCap(osSetPenSize(\"\", 5), \"end\", \"flat\")"),
    };

    // The chain section's one case: the row's whole chain in one nested
    // expression, the pin's OsslDrawTests command set in its own order.
    private static readonly (string Name, string Expr)[] ChainCases =
    {
        ("full", "osSetPenCap(osSetPenColour(osSetPenColor(osSetPenColor(osSetPenSize(osSetFontName(osSetFontSize(osDrawTranslationTransform(osDrawScaleTransform(osDrawRotationTransform(osDrawResetTransform(\"\"), 90.0), 2.0, 3.0), 4.0, 5.0), 24), \"Arial\"), 3), \"Red\"), <1.0, 0.0, 0.0>, 0.5), \"Green\"), \"both\", \"round\")"),
    };

    private static string PenFontTransformsScript((string Name, string Expr)[] cases)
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
    /// The four sections, one solo-prim harness each: the transforms with
    /// the float spellings, the font commands, the pen commands with the
    /// three colour forms, and the row's whole chain.
    /// </summary>
    private static string RunPenFontTransforms(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunPenFontTransformsSection(sb, "transforms", yengine, PenFontTransformsScript(TransformsCases), TransformsCases);
        RunPenFontTransformsSection(sb, "font", yengine, PenFontTransformsScript(FontCases), FontCases);
        RunPenFontTransformsSection(sb, "pen", yengine, PenFontTransformsScript(PenCases), PenCases);
        RunPenFontTransformsSection(sb, "chain", yengine, PenFontTransformsScript(ChainCases), ChainCases);
        return sb.ToString();
    }

    /// <summary>
    /// A harness for the sections: the chat throttle's config the said runs
    /// use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness PenFontTransformsHarness(bool yengine)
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
    private static void RunPenFontTransformsSection(
        StringBuilder sb, string section, bool yengine, string script, (string Name, string Expr)[] cases)
    {
        using var h = PenFontTransformsHarness(yengine);
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = PenFontTransformsPrim,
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
            throw new InvalidOperationException("the pen-font-transforms script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the pen-font-transforms script is " + h.RunStateOf(item));
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != cases.Length)
            throw new InvalidOperationException($"the pen-font-transforms run said {said} channel-0 lines, not {cases.Length}");
        int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (errors != 0)
            throw new InvalidOperationException($"the pen-font-transforms run shouted {errors} times, not none");

        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        foreach (var (channel, message) in h.SaidOn.ToList())
        {
            if (channel != 0)
                throw new InvalidOperationException("the pen-font-transforms script said on channel " + channel);
            Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
    }
}