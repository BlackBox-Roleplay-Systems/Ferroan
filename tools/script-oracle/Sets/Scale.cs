// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// scale.txt: the G12 Scale row's recording — Q432c's llGetScale and
// llSetScale worked example (three sections on three part states, one
// harness each) extended by Q498 with the row's other three functions,
// llScaleByFactor, llGetMaxScaleFactor and llGetMinScaleFactor
// (LSLSystemAPI.cs 2049-2109 at Pin10 7dbaf74dd6):
//
// - root: a prim whose scale is not the default (<2, 0.5, 1.25>). The script
//   reads it, writes it, reads it back, and probes the pin's clamp chain —
//   the [0.01, 64] the function applies per axis (LSLSystemAPI.cs
//   2045-2047), then the scene's nonphysical resize limits 0.001/256
//   (SceneObjectPart.cs Resize, Scene.cs 206/211) — below, above, at the
//   bounds, with a NaN axis (which rides both clamps to 256: .NET 10's
//   Math.Min/Max answer NaN — the oracle's runtime propagates it — and
//   OpenMetaverse's Utils.Clamp, the class Resize resolves to, tests
//   value < max first, so the maximum answers; the generic Util.Clamp<T>
//   at Util.cs 644-653 is a different class Resize never calls) and with
//   an infinite one. The Q498 cases then read the two
//   factor folds, set the scale to two values whose quotients make the
//   five-place rounding observable (64/0.75f and 1/(1.9f/0.01f)), and walk
//   llScaleByFactor: a factor at or below zero, one crossing 64, one the
//   group's own check refuses, an accepted factor read back, the products
//   exactly at both bounds (the pin's comparisons are strict, 2062-2063),
//   a last accepted factor, and a NaN factor — the pin's hole (every
//   comparison with a NaN is false), which rides the clamp to 256 exactly
//   as llSetScale's NaN axis does.
// - physical: the same prim with PrimFlags.Physics, the state
//   ParentGroup.UsesPhysics reads (SceneObjectGroup.cs 510-514). Every
//   llSetScale write is the pin's no-op (LSLSystemAPI.cs 2043-2044) and
//   every read the untouched initial scale; the run proves the section is
//   not the root's. llScaleByFactor checks no physics flag, so the same
//   section's Q498 cases scale the physical part — the recording carries
//   the difference between the two functions' physics stances.
// - linkset: a root and a child, the script in the child, the child one
//   metre east, two north and half a metre up of the root so the link
//   absorbs a non-zero OffsetPosition. The pin's m_host is the part itself
//   (LSLSystemAPI.cs 199), so the child answers its own scale and resizes
//   itself; llScaleByFactor is the group's call, so it scales every part
//   and the non-root parts' offsets (2066-2072). The recording carries the
//   root's scale before and after, the child's scale after and the child's
//   offset before and after, read from the parts the scene holds, so a
//   write that hit the root
//   instead — or a read of the root for the child — or a factor call that
//   scaled only the host part, or one that skipped the offset, fails the
//   compare.
//
// The answers are the script's own exact F and V text (the pin's float
// spelling: sign, 24-bit significand, power of two), one llSay line per case
// on channel 0. scale.lsl is the script, scale-cases.txt the name and
// expression of every case. The Rust compare in
// crates/ferroan-scene/src/frame/tests/scale_replay.rs replays each section
// on the Ferroan frame through the region-start path — the entry the
// production region start runs — and reads the part scales and the child's
// offset back through the frame.
//
// The section runs rezz into the placed part (TaskInventoryHelpers.AddScript
// plus the engine's OnRezScript through reflection, the harness's
// RezScriptInto), which is the rez entry; the answers are the engine's and
// the part's, not the region start's — the scale the script reads is the
// part's own scale on either entry, and the Ferroan compare runs the
// region-start entry the bridge's part owner serves.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ScaleSet : RecordingSet
    {
        public override string Name => "scale";

        public override string Record(string revision, bool yengine) => RunScale(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("scale.lsl", ScaleScript), ("scale-cases.txt", CasesText(ScaleCases)) };
    }

    // ── The scale cases (Q432c, the G12 Scale row) ────────────────────────────

    // NaN and the infinity are made at run time, as the vector cases do
    // (TB253): the pin's constant pool gives every literal one sign, and a
    // folded constant would not be the value the clamps see.
    private const string ScaleNan = "llSqrt(-1.0)";
    private const string ScaleInf = "llPow(0.0,-1.0)";

    // The sequence helper every write case calls: one llSetScale, then the
    // llGetScale the write must answer. The read-back is the write's proof —
    // a section whose write lands nowhere answers the section's initial scale
    // on every case, and a section whose read lies answers something else.
    private const string ScaleHelper =
        "string SC(vector v)\n{\n    llSetScale(v);\n    return V(llGetScale());\n}\n\n";

    // Q498's helpers: SF is llScaleByFactor's answer as text, and the
    // set-then-read cases are functions, because an LSL expression cannot
    // sequence statements. FS and the bound helpers also keep one scene
    // call per statement: the two engines this row records on disagreed
    // about a concatenation's evaluation order — the pin's Phlox ran the
    // left operand first, the engine Ferroan builds ran the right one
    // first — and a recorded line must not depend on an order LSL leaves
    // unspecified, so each helper assigns the answer to a local before
    // the read-back runs. The two rounding cases set the scale to values
    // whose quotients make the five-place rounding observable: 64/0.75f is
    // 85.33333587646484, whose rounded 85.33334 is a different float, and
    // 1.9f/0.01f is 190 exactly, whose reciprocal's rounded 0.00526 is a
    // different float from the unrounded 0.005263158120214939.
    private const string ScaleFactorHelper =
        "string SF(float f)\n{\n    return (string)llScaleByFactor(f);\n}\n\n"
        + "string FS(float f)\n{\n    integer r = llScaleByFactor(f);\n    return (string)r + \" \" + V(llGetScale());\n}\n\n"
        + "string RND_MAX()\n{\n    llSetScale(<0.75,0.75,0.75>);\n    return F(llGetMaxScaleFactor());\n}\n\n"
        + "string RND_MIN()\n{\n    llSetScale(<1.9,1.9,1.9>);\n    return F(llGetMinScaleFactor());\n}\n\n"
        + "string BOUND_UP()\n{\n    llSetScale(<32.0,1.0,1.0>);\n    integer r = llScaleByFactor(2.0);\n    return (string)r + \" \" + V(llGetScale());\n}\n\n"
        + "string BOUND_DOWN()\n{\n    llSetScale(<1.0,1.0,1.0>);\n    integer r = llScaleByFactor(0.01);\n    return (string)r + \" \" + V(llGetScale());\n}\n\n";

    private static readonly (string Name, string Expr)[] ScaleCases =
    {
        ("get_initial", "V(llGetScale())"),
        ("set_roundtrip", "SC(<2.5,-3.25,0.75>)"),
        ("set_identity", "SC(<1.0,1.0,1.0>)"),
        ("set_below_floor", "SC(<0.001,0.0,-1.0>)"),
        ("set_above_ceiling", "SC(<100.0,64.0,255.9>)"),
        ("set_at_bounds", "SC(<0.01,64.0,1.0>)"),
        ("set_nan", "SC(<" + ScaleNan + ",1.0,2.0>)"),
        ("set_inf", "SC(<" + ScaleInf + ",1.0,2.0>)"),
        // Q498: the two factor folds read first, on the state the set cases
        // left (the physical section's, untouched by them), then the rounding
        // pair, then llScaleByFactor's walk: the guards, the crossings, the
        // group's own check, an accepted factor read back, the products
        // exactly at both bounds, a last accepted factor, and the NaN factor
        // the pin's comparisons let through.
        ("factor_max_initial", "F(llGetMaxScaleFactor())"),
        ("factor_min_initial", "F(llGetMinScaleFactor())"),
        ("factor_round_max", "RND_MAX()"),
        ("factor_round_min", "RND_MIN()"),
        ("factor_zero", "SF(0.0)"),
        ("factor_negative", "SF(-2.0)"),
        ("factor_too_big", "SF(64.0)"),
        ("factor_group_check", "SF(33.0)"),
        ("factor_success", "FS(0.5)"),
        ("factor_upper_bound", "BOUND_UP()"),
        ("factor_lower_bound", "BOUND_DOWN()"),
        ("factor_offset_last", "FS(3.0)"),
        ("factor_nan", "FS(" + ScaleNan + ")"),
    };

    // The script: the exact-text functions, the sequence helper, Q498's
    // factor helpers, then one llSay line per case in list order, as the
    // vector cases are built.
    private static string ScaleScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(ScaleHelper);
            sb.Append(ScaleFactorHelper);
            sb.Append("default\n{\n    state_entry()\n    {\n");
            foreach (var (name, expr) in ScaleCases)
            {
                sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
            }
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // The root's scale in the root and physical sections and the linkset's
    // root, and the child's own: distinctive on every axis, so a read of the
    // wrong part or of the default answers different text.
    private static readonly Vector3 ScaleRoot = new(2.0f, 0.5f, 1.25f);
    private static readonly Vector3 ScaleChild = new(1.0f, 2.0f, 0.5f);

    // Q498: where the linkset section places the child before the link, and
    // the OffsetPosition the link absorbs from that placement — the value
    // llScaleByFactor scales on the non-root parts (2070-2071) and the
    // recording carries around the run. The two are the same vector: the
    // root sits at the origin, so the absorbed offset is the placement.
    private static readonly Vector3 ScaleChildAt = new(1.0f, 2.0f, 0.5f);
    private static readonly Vector3 ScaleChildOffset = new(1.0f, 2.0f, 0.5f);

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The three sections, one harness each: the root prim's own scale
    /// written and read back, the physical prim's no-op, and the linkset
    /// child's own scale with the root's untouched. Every section is the same
    /// script on a different part state, so the sections' answers tell the
    /// three states apart by name.
    /// </summary>
    private static string RunScale(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        string scriptHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ScaleScript)));

        // ── root: the prim's own scale, written and read back ──
        using (var h = ScaleHarness(yengine))
        {
            var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = PrimName,
                UUID = Source,
                Scale = ScaleRoot,
            };
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            var run = RunScaleSection(h, part);
            Line(sb, "section root");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            WriteScaleSaid(sb, run.Said);
            Line(sb, "queue " + run.Queue);
        }

        // ── physical: the pin's no-op state ──
        using (var h = ScaleHarness(yengine))
        {
            var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
            {
                Name = PrimName,
                UUID = Source,
                Scale = ScaleRoot,
            };
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            // The flag after the part is in the scene, as the pin's own flag
            // tests set it (HoverWaterFlagTests): the scene never sees a
            // physical part here, so no actor is made and UsesPhysics reads
            // the flag alone — exactly what llSetScale consults.
            part.AddFlag(PrimFlags.Physics);
            var run = RunScaleSection(h, part);
            Line(sb, "section physical");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            WriteScaleSaid(sb, run.Said);
            Line(sb, "queue " + run.Queue);
        }

        // ── linkset: the child answers its own scale ──
        using (var h = ScaleHarness(yengine))
        {
            var root = SceneHelpers.AddSceneObject(h.Scene, "ScaleRoot", Owner);
            var childGroup = SceneHelpers.AddSceneObject(h.Scene, "ScaleChild", Owner);
            var child = childGroup.RootPart;
            // Q498: the child sits off the root before the link, so the
            // absorbed OffsetPosition is non-zero and llScaleByFactor's
            // offset scaling (2070-2071) is observable in the recording.
            childGroup.AbsolutePosition = ScaleChildAt;
            root.LinkToGroup(childGroup);
            root.RootPart.Scale = ScaleRoot;
            child.Scale = ScaleChild;
            // OnRezScript resolves the script's host through this very
            // lookup (PhloxEngine.cs), so a child the scene no longer
            // resolves would rez into a null host and answer the null host's
            // <1, 1, 1> — the run fails here instead of recording it.
            Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
                "the scene does not resolve the child part after linking");
            // The link absorbs the placement as the child's offset (the root
            // sits at the origin under an identity rotation, so the offset is
            // the placement exactly); the recording carries it around the run
            // and the Ferroan replay stores the same one.
            Require(child.OffsetPosition == ScaleChildOffset,
                "the linked child's OffsetPosition is not the placement's");
            // Both before-reads are captured before the run: the NaN factor
            // is the last case, so a late read of the child's offset would
            // answer the three NaNs the run leaves behind.
            Vector3 rootBefore = root.RootPart.Scale;
            Vector3 offsetBefore = child.OffsetPosition;
            var run = RunScaleSection(h, child);
            Line(sb, "section linkset");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            Line(sb, "root-scale before " + V(rootBefore));
            Line(sb, "child-offset before " + V(offsetBefore));
            WriteScaleSaid(sb, run.Said);
            Line(sb, "root-scale after " + V(root.RootPart.Scale));
            Line(sb, "child-scale after " + V(child.Scale));
            Line(sb, "child-offset after " + V(child.OffsetPosition));
            Line(sb, "queue " + run.Queue);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the scale sections: the chat throttle's config the said
    /// runs use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness ScaleHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// One section's run: rez the scale script into <paramref name="part"/>,
    /// pump until it said every case and waits, and record the lines and the
    /// queue. The run fails loudly unless the script settled on every case.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunScaleSection(
        SchedulerHarness h, SceneObjectPart part)
    {
        UUID item = h.RezScriptInto(part, ScaleScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= ScaleCases.Length && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the scale script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the scale script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != ScaleCases.Length)
            throw new InvalidOperationException($"the scale run said {h.SaidOn.Count} lines, not {ScaleCases.Length}");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>One section's said lines, every one on channel 0, as hex.</summary>
    private static void WriteScaleSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel != 0)
                throw new InvalidOperationException("the scale script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }
}