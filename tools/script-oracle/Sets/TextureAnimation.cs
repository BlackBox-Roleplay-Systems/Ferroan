// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// texture-animation.txt: Q432d's worked example for need 1 —
// llSetLinkTextureAnim, the eight-argument scene write (five integers and
// three floats) that overflowed the four-integer scene grammar before
// Q432d widened it — recorded on the pin's Phlox engine (LSLSystemAPI.cs
// 9647-9652, SetPrimTextureAnim 7532-7548, AddTextureAnimation
// SceneObjectPart.cs 2186-2207, GetLinkParts 7050-7079, Pin10
// 7dbaf74dd6), four sections:
//
// - root: a solo prim. The script writes through LINK_THIS with the full
//   flag word (ANIM_ON|SMOOTH|LOOP|PING_PONG = 27), the ALL_SIDES face,
//   sizes 8 and 8, and start/length/rate 0.5/2.0/1.0. The state line
//   carries the part's 16 bytes: the flag byte, the face byte 255
//   (ALL_SIDES), the two size bytes, and the three floats as
//   little-endian — `Utils.FloatToBytesSafepos` is `BitConverter` on the
//   pin's platform.
// - linkset: a root and a child, the script in the root. The script writes
//   the child (link 2) with a truncating blob — face 1, sizex 300 and
//   sizey -1, which the pin's unsigned casts carry as 44 and 255, and
//   floats 1.5/-0.5/0.25 — then the root (link 1) with a different blob,
//   then a link past the last prim (9 of 2) that must change nothing. The
//   state lines carry both parts, so a write that hit the wrong prim or a
//   link selection that took the out-of-range number fails the compare.
// - set: a root and a child. The script writes LINK_SET once; both parts'
//   state lines carry the same blob — the fan-out the pin's GetLinkParts
//   runs for the constant.
// - clear: a solo prim. The script writes an animation, then the off mode
//   (the literal 0: the engine's builtins.txt declares ANIM_ON but no
//   ANIM_OFF, and the pin's own constant table carries none either — the
//   off mode exists only as the C# enum `Primitive.TextureAnimMode`); the
//   state line carries the empty bytes the pin's AddTextureAnimation
//   stores for the off mode, which also clears what the part carried.
//
// The animation has no LSL getter, so the recording observes the parts'
// final bytes: one section per fact that must stay separately observable,
// and the case names and expressions ride in the per-section
// `-cases.txt` lists exactly as the gltf set's do. The queue line is 0
// everywhere: texture animation posts no script event — the pin's
// AddTextureAnimation fires none, and `llSetTextureAnim`'s sibling
// `llSetLinkTexture` sleeps where this one does not.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class TextureAnimationSet : RecordingSet
    {
        public override string Name => "texture-animation";

        public override string Record(string revision, bool yengine) =>
            RunTextureAnimation(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] {
                ("texture-animation-root.lsl", TaRootScript),
                ("texture-animation-root-cases.txt", CasesText(TaRootCases)),
                ("texture-animation-linkset.lsl", TaLinksetScript),
                ("texture-animation-linkset-cases.txt", CasesText(TaLinksetCases)),
                ("texture-animation-set.lsl", TaSetScript),
                ("texture-animation-set-cases.txt", CasesText(TaSetCases)),
                ("texture-animation-clear.lsl", TaClearScript),
                ("texture-animation-clear-cases.txt", CasesText(TaClearCases)),
            };
    }

    // ── The pinned ids of this set, distinct from every other set's ──────────

    // The root prim of every section and the linkset sections' child.
    private static readonly UUID TaRoot = new("00000000-0000-0000-0000-0000432d0001");
    private static readonly UUID TaChild = new("00000000-0000-0000-0000-0000432d0002");

    // ── The scripts ──────────────────────────────────────────────────────────

    // The one helper every section's cases run through: the write answers
    // void, so the case says the marker and the recording reads the part's
    // bytes beside it.
    private const string TaHelper =
        "string TA(integer link, integer mode, integer face, integer sx, integer sy, float st, float ln, float rt)\n"
        + "{\n"
        + "    llSetLinkTextureAnim(link, mode, face, sx, sy, st, ln, rt);\n"
        + "    return \"done\";\n"
        + "}\n\n";

    // The root section's single case: the full flag word, the ALL_SIDES
    // face and the three timing floats.
    private static readonly (string Name, string Expr)[] TaRootCases =
    {
        ("this", "TA(LINK_THIS, ANIM_ON | SMOOTH | LOOP | PING_PONG, ALL_SIDES, 8, 8, 0.5, 2.0, 1.0)"),
    };

    // The linkset section's three cases, in post order: the child's
    // truncating write, the root's own, and the past-the-end link that
    // changes nothing. The last write to each part is the fact its state
    // line carries.
    private static readonly (string Name, string Expr)[] TaLinksetCases =
    {
        ("child", "TA(2, ANIM_ON | ROTATE, 1, 300, -1, 1.5, -0.5, 0.25)"),
        ("root", "TA(1, ANIM_ON | REVERSE, 0, 4, 6, -1.5, 0.25, 3.0)"),
        ("past", "TA(9, ANIM_ON | LOOP | PING_PONG, 3, 1, 2, 9.0, 9.0, 9.0)"),
    };

    // The LINK_SET section's single case: the constant's fan-out over both
    // parts of the linkset.
    private static readonly (string Name, string Expr)[] TaSetCases =
    {
        ("set", "TA(LINK_SET, ANIM_ON | LOOP | PING_PONG, 2, 2, 3, 7.5, -2.25, 0.125)"),
    };

    // The clear section's two cases: an animation on, then the off mode —
    // the literal 0 the engine's constant table leaves the script with.
    private static readonly (string Name, string Expr)[] TaClearCases =
    {
        ("on", "TA(LINK_ROOT, ANIM_ON | SMOOTH | LOOP | PING_PONG, ALL_SIDES, 8, 8, 0.5, 2.0, 1.0)"),
        ("off", "TA(LINK_ROOT, 0, 0, 0, 0, 0.0, 0.0, 0.0)"),
    };

    private static string TaRootScript => TaBuild(TaRootCases);

    private static string TaLinksetScript => TaBuild(TaLinksetCases);

    private static string TaSetScript => TaBuild(TaSetCases);

    private static string TaClearScript => TaBuild(TaClearCases);

    private static string TaBuild((string Name, string Expr)[] cases)
    {
        var sb = new StringBuilder(TaHelper);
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
    /// The four sections, one harness each: the solo prim's full write, the
    /// linkset's per-link selection and out-of-range no-op, the LINK_SET
    /// fan-out, and the off mode's clear.
    /// </summary>
    private static string RunTextureAnimation(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        RunTaSolo(sb, "root", yengine, TaRootScript, TaRootCases);
        RunTaLinkset(sb, "linkset", yengine, TaLinksetScript, TaLinksetCases);
        RunTaLinkset(sb, "set", yengine, TaSetScript, TaSetCases);
        RunTaSolo(sb, "clear", yengine, TaClearScript, TaClearCases);
        return sb.ToString();
    }

    /// <summary>
    /// A harness for the texture-animation sections: the chat throttle's
    /// config the said runs use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness TaHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// One solo section: the prim with the given script rezzed into it, and
    /// the part's final animation bytes on the state line.
    /// </summary>
    private static void RunTaSolo(
        StringBuilder sb, string section, bool yengine, string script, (string Name, string Expr)[] cases)
    {
        using var h = TaHarness(yengine);
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = TaRoot,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        var run = RunTaScript(h, part, section, script, cases.Length);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sides " + part.GetNumberOfSides());
        Line(sb, "prim root " + TaRoot + " owner " + Owner + " mask " + part.OwnerMask.ToString("x8", CultureInfo.InvariantCulture));
        WriteTaSaid(sb, run.Said);
        WriteTaAnim(sb, "root", part);
        Line(sb, "queue " + run.Queue);
    }

    /// <summary>
    /// One linkset section: the root and the child as pinned parts, the
    /// script in the root, both parts' final animation bytes on the state
    /// lines.
    /// </summary>
    private static void RunTaLinkset(
        StringBuilder sb, string section, bool yengine, string script, (string Name, string Expr)[] cases)
    {
        using var h = TaHarness(yengine);
        var root = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = TaRoot,
        };
        var rootGroup = new SceneObjectGroup(root);
        h.Scene.AddNewSceneObject(rootGroup, false);
        rootGroup.AbsolutePosition = PrimAt;
        var child = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = "Child",
            UUID = TaChild,
        };
        var childGroup = new SceneObjectGroup(child);
        h.Scene.AddNewSceneObject(childGroup, false);
        // OnRezScript resolves the script's host through the scene's own
        // lookup (PhloxEngine.cs), so a child the scene no longer resolves
        // after the link would rez into a null host; the run fails here
        // instead of recording it.
        rootGroup.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        var run = RunTaScript(h, root, section, script, cases.Length);
        Line(sb, "section " + section);
        Line(sb, "engine " + h.Engine.Name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "sides " + root.GetNumberOfSides());
        Line(sb, "prim root " + TaRoot + " owner " + Owner + " mask " + root.OwnerMask.ToString("x8", CultureInfo.InvariantCulture));
        Line(sb, "prim child " + TaChild + " owner " + Owner + " mask " + child.OwnerMask.ToString("x8", CultureInfo.InvariantCulture));
        WriteTaSaid(sb, run.Said);
        WriteTaAnim(sb, "root", root);
        WriteTaAnim(sb, "child", child);
        Line(sb, "queue " + run.Queue);
    }

    /// <summary>
    /// One section's run: rez the script into <paramref name="part"/>, pump
    /// until it said every case and waits, and record the lines and the
    /// queue. The write answers void and shouts nothing — the pin's body is
    /// a loop over the selection with no error path — so a say off channel 0
    /// or any debug-channel line fails the run.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunTaScript(
        SchedulerHarness h, SceneObjectPart part, string section, string script, int caseCount)
    {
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
                () => h.SaidOn.Count(s => s.Channel == 0) >= caseCount && h.RunStateOf(item) == "Waiting",
                Cap))
            throw new InvalidOperationException("the texture-animation script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the texture-animation script is " + h.RunStateOf(item));
        int said = h.SaidOn.Count(s => s.Channel == 0);
        if (said != caseCount)
            throw new InvalidOperationException($"the texture-animation run said {said} channel-0 lines, not {caseCount}");
        int errors = h.SaidOn.Count(s => s.Channel == DebugChannel);
        if (errors != 0)
            throw new InvalidOperationException($"the texture-animation run shouted {errors} times, not none");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>One section's said lines on channel 0, as hex.</summary>
    private static void WriteTaSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel == 0)
                Line(sb, "said 0 " + Hex(Encoding.UTF8.GetBytes(message)));
            else
                throw new InvalidOperationException("the texture-animation script said on channel " + channel);
        }
    }

    /// <summary>
    /// One part's final texture animation, as the recording's state line:
    /// the bytes the pin's `AddTextureAnimation` stored, hex-encoded, or
    /// `empty` for the off mode's `Utils.EmptyBytes`. The Ferroan compare
    /// reads the same bytes back through the frame.
    /// </summary>
    private static void WriteTaAnim(StringBuilder sb, string prefix, SceneObjectPart part)
    {
        byte[]? anim = part.TextureAnimation;
        Require(anim is not null, "the part carries no TextureAnimation at all");
        Line(sb, prefix + "-anim " + (anim!.Length == 0 ? "empty" : Hex(anim)));
    }
}