// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// position.txt: Q497's ten pose calls — llGetPos, llGetLocalPos, llGetRot,
// llGetLocalRot, llGetRootPosition, llGetRootRotation, llSetPos, llSetRot,
// llSetLocalRot and llSetRegionPos (the G12.3 Position and rotation row) —
// three sections on three part states, one harness each, mirroring the scale
// and ground sets:
//
// - root: a solo prim at (128, 128, 30) over a flat 20.0 heightmap. The
//   script reads the three position functions, writes with llSetPos (a short
//   move and a move past the unattached root's 10 m cap, SetPrimLocalPos
//   LSLSystemAPI.cs 7591-7592), answers llSetRegionPos inside the region,
//   more than 10 m off it, past the edge with no region there (the harness
//   grid service is null, RegionExistsAt 2248-2254), well below ground and
//   just below it (2224-2245), then writes the two rotations.
// - physical: the same prim with PrimFlags.Physics. llSetRegionPos is the
//   pin's no-op there (2215: `group.UsesPhysics` returns 0), so every region
//   case answers 0 and leaves the prim where llSetPos put it; llSetPos itself
//   carries no physics gate (SetPrimLocalPos 7583-7600) and still moves the
//   root, which the recording shows by contrasting the two.
// - linkset: a root turned 180 degrees about Z (0, 0, 1, 0) with the script
//   in a child at offset (4, 0, 0). The child answers its own local position
//   and rotation and the root's, its world position is the root's group
//   position plus its offset turned by the root's rotation (AbsolutePosition
//   1367, `OffsetPosition * RootPart.RotationOffset`), and llSetRot on the
//   child is the root's rotation times the one given (2014-2016) while
//   llSetLocalRot stores the normalised one directly (2023).
//
// The position answers are the script's own exact F and V text (the pin's
// float spelling: sign, 24-bit significand, power of two), one llSay line per
// case on channel 0, and llSetRegionPos's answer is its integer beside the
// position it left. The three rotation reads are the script's (string) cast of
// the rotation — the engine's five-fractional-digit text
// (QuaternionToStringWith5FractionalDigits, Encoding.cs 145) — and the two
// rotation writes are read back bit-exact from the parts the scene holds, the
// mechanism scale.txt's root-scale lines already use: `root-rot`/`child-rot`
// before and after the run, four "R"-format components the Rust replay
// compares with to_bits(). LSL exposes no exact rotation text (the shared
// ExactText has only F and V), so the rotation values ride the direct-read
// channel; llSetRot's non-unit input <0, 0, 2, 2> is the last state-changing
// case, so the after-read carries its normalisation and, on the child, the
// root-rotation product.
//
// position.lsl is the script, position-cases.txt the name and expression of
// every case. The Rust compare in
// crates/ferroan-scene/src/frame/tests/position_replay.rs replays each section
// on the Ferroan frame through the region-start path over the same flat
// heightmap, the same prim placements and the same part rotations.
//
// The section runs rezz into the placed part (TaskInventoryHelpers.AddScript
// plus the engine's OnRezScript through reflection, the harness's
// RezScriptInto), which is the rez entry. The pin's own tests of these very
// functions are SetRegionPosTests (the inside, off-region, past-the-edge,
// physical, just-below and well-below cases), LlSetPosSharesPrimPositionTests
// (the 10 m root cap and the child's offset) and PositionRotationForceTests
// (SetRotInAChildIsOffsetByTheRootsRotation, SetRotNormalisesTheRotation,
// SetLocalRotNormalisesTheRotation). The pin's ScriptSleep(200) after the
// three pose writes is an anti-abuse pause that changes no recorded value; the
// Ferroan bridge carries no sleep (docs/found/Q497.md).

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class PositionSet : RecordingSet
    {
        public override string Name => "position";

        public override string Record(string revision, bool yengine) => RunPosition(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("position.lsl", PositionScript), ("position-cases.txt", CasesText(PositionCases)) };
    }

    // ── The position cases (Q497, the G12.3 row) ──────────────────────────────

    private static readonly (string Name, string Expr)[] PositionCases =
    {
        // The three position reads, then the three rotation reads (the engine's
        // five-fractional-digit (string) cast), at the section's initial state.
        ("get_pos", "V(llGetPos())"),
        ("get_local_pos", "V(llGetLocalPos())"),
        ("get_root_pos", "V(llGetRootPosition())"),
        ("get_rot", "(string)llGetRot()"),
        ("get_local_rot", "(string)llGetLocalRot()"),
        ("get_root_rot", "(string)llGetRootRotation()"),
        // llSetPos: a short move (the unattached root's anchor is where it is,
        // 7588-7590) and a move past its 10 m cap, which stops at the cap
        // along the same line. The anchor of case 8 is case 7's destination
        // (120, 128, 30), and <150, 168, 30> is 50 m from it — a perfect
        // square, so the cap's sqrt is exact on both sides.
        ("set_pos_short", "SP(<120, 128, 30>)"),
        ("set_pos_over_cap", "SP(<150, 168, 30>)"),
        // llSetRegionPos: inside the region (TRUE), more than 10 m off it
        // (FALSE, no move), past the edge with no region there (FALSE, no
        // move), well below ground (FALSE, moved to ground) and just below it
        // (TRUE, moved to ground). The ground is the flat 20.0.
        ("set_region_in", "SR(<100, 100, 25>)"),
        ("set_region_off", "SR(<300, 100, 25>)"),
        ("set_region_past_edge", "SR(<260, 100, 25>)"),
        ("set_region_under", "SR(<100, 100, 5>)"),
        ("set_region_just_under", "SR(<100, 100, 19.95>)"),
        // The two rotation writes. llSetLocalRot reads back through the
        // engine's (string) cast; llSetRot's non-unit input is the last
        // state-changing case, so the bit-exact after-reads carry its
        // normalisation and the child's root-rotation product.
        ("set_local_rot", "SLR(<3, 0, 0, 4>)"),
        ("set_rot", "SRot(<0, 0, 2, 2>)"),
    };

    // The script: the exact-text functions, the four write helpers, then one
    // llSay line per case in list order, as the scale and ground cases are
    // built.
    private static string PositionScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(PositionHelpers);
            sb.Append("default\n{\n    state_entry()\n    {\n");
            foreach (var (name, expr) in PositionCases)
            {
                sb.Append("        llSay(0, \"").Append(name).Append(" \" + ").Append(expr).Append(");\n");
            }
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // The write helpers: llSetPos then the position it left; llSetRegionPos
    // then its integer and the position it left; llSetLocalRot then the local
    // rotation it stored; llSetRot then a marker, its effect read back
    // bit-exact from the part.
    private const string PositionHelpers =
        "string SP(vector v)\n{\n    llSetPos(v);\n    return V(llGetPos());\n}\n\n"
        + "string SR(vector v)\n{\n    integer r = llSetRegionPos(v);\n    return (string)r + \" \" + V(llGetPos());\n}\n\n"
        + "string SLR(rotation r)\n{\n    llSetLocalRot(r);\n    return (string)llGetLocalRot();\n}\n\n"
        + "string SRot(rotation r)\n{\n    llSetRot(r);\n    return \"set\";\n}\n\n";

    // The section placements. The root and physical sections stand the prim at
    // (128, 128, 30), the position SetRegionPosTests' harness uses; the
    // linkset root is turned 180 degrees about Z — exact, and its product with
    // the child's normalised rotation stays axis-aligned, so every component
    // the bit-exact read carries is association-independent — with the child
    // at offset (4, 0, 0). The ground is flat 20.0 under every section.
    private static readonly Vector3 PositionRootAt = new(128f, 128f, 30f);
    private static readonly Quaternion PositionRootRot = new(0f, 0f, 1f, 0f);
    private static readonly Vector3 PositionChildOffset = new(4f, 0f, 0f);
    private const float PositionGround = 20.0f;

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The three sections, one harness each: the root prim's own pose written
    /// and read back, the physical prim's llSetRegionPos no-op beside its
    /// llSetPos move, and the linkset child's own pose with the root's turn
    /// and the root-rotation product. Every section is the same script on a
    /// different part state, so the sections' answers tell the three states
    /// apart by name.
    /// </summary>
    private static string RunPosition(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        string scriptHash = Hex(SHA256.HashData(Encoding.UTF8.GetBytes(PositionScript)));

        // ── root: the prim's own pose, read and written ──
        using (var h = PositionHarness(yengine))
        {
            FillGround(h.Scene);
            var part = PositionPrim(h);
            Quaternion rootBefore = part.RotationOffset;
            var run = RunPositionSection(h, part);
            Line(sb, "section root");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            Line(sb, "root-rot before " + RotQuad(rootBefore));
            WritePositionSaid(sb, run.Said);
            Line(sb, "root-rot after " + RotQuad(part.RotationOffset));
            Line(sb, "queue " + run.Queue);
        }

        // ── physical: the pin's llSetRegionPos no-op ──
        using (var h = PositionHarness(yengine))
        {
            FillGround(h.Scene);
            var part = PositionPrim(h);
            // The flag after the part is in the scene, as the scale set's
            // physical section sets it: the scene never sees a physical part
            // here, so no actor is made and UsesPhysics reads the flag alone —
            // exactly what llSetRegionPos consults (2215).
            part.AddFlag(PrimFlags.Physics);
            Quaternion physBefore = part.RotationOffset;
            var run = RunPositionSection(h, part);
            Line(sb, "section physical");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            Line(sb, "root-rot before " + RotQuad(physBefore));
            WritePositionSaid(sb, run.Said);
            Line(sb, "root-rot after " + RotQuad(part.RotationOffset));
            Line(sb, "queue " + run.Queue);
        }

        // ── linkset: the child answers its own pose, the root's turn ──
        using (var h = PositionHarness(yengine))
        {
            FillGround(h.Scene);
            var root = SceneHelpers.AddSceneObject(h.Scene, "PositionRoot", Owner);
            var childGroup = SceneHelpers.AddSceneObject(h.Scene, "PositionChild", Owner);
            var child = childGroup.RootPart;
            root.LinkToGroup(childGroup);
            root.AbsolutePosition = PositionRootAt;
            root.RootPart.UpdateRotation(PositionRootRot);
            // OnRezScript resolves the script's host through this very lookup
            // (PhloxEngine.cs), so a child the scene no longer resolves would
            // rez into a null host and answer the null host's pose — the run
            // fails here instead of recording it.
            Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
                "the scene does not resolve the child part after linking");
            child.OffsetPosition = PositionChildOffset;
            Quaternion rootBefore = root.RootPart.RotationOffset;
            Quaternion childBefore = child.RotationOffset;
            var run = RunPositionSection(h, child);
            Line(sb, "section linkset");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "script " + scriptHash);
            Line(sb, "root-rot before " + RotQuad(rootBefore));
            Line(sb, "child-rot before " + RotQuad(childBefore));
            WritePositionSaid(sb, run.Said);
            Line(sb, "root-rot after " + RotQuad(root.RootPart.RotationOffset));
            Line(sb, "child-rot after " + RotQuad(child.RotationOffset));
            Line(sb, "queue " + run.Queue);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the position sections: the chat throttle's config the said
    /// runs use and the ChatModule that records every llSay.
    /// </summary>
    private static SchedulerHarness PositionHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>The flat 20.0 heightmap under every section, the ground
    /// llSetRegionPos clamps to (SetRegionPosTests.FlatGround).</summary>
    private static void FillGround(Scene scene)
    {
        var map = scene.Heightmap;
        for (int x = 0; x < map.Width; x++)
            for (int y = 0; y < map.Height; y++)
                map[x, y] = PositionGround;
    }

    /// <summary>A solo prim at the section position, placed the way the scale
    /// and ground sections place theirs.</summary>
    private static SceneObjectPart PositionPrim(SchedulerHarness h)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PositionRootAt;
        return part;
    }

    /// <summary>
    /// One section's run: rez the position script into <paramref name="part"/>,
    /// pump until it said every case and waits, and record the lines and the
    /// queue. The run fails loudly unless the script settled on every case.
    /// </summary>
    private static (List<(int Channel, string Message)> Said, int Queue) RunPositionSection(
        SchedulerHarness h, SceneObjectPart part)
    {
        UUID item = h.RezScriptInto(part, PositionScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= PositionCases.Length && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the position script did not say every case: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the position script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != PositionCases.Length)
            throw new InvalidOperationException($"the position run said {h.SaidOn.Count} lines, not {PositionCases.Length}");
        return (h.SaidOn.ToList(), tap.Queue().Count);
    }

    /// <summary>One section's said lines, every one on channel 0, as hex.</summary>
    private static void WritePositionSaid(StringBuilder sb, List<(int Channel, string Message)> said)
    {
        foreach (var (channel, message) in said)
        {
            if (channel != 0)
                throw new InvalidOperationException("the position script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }

    /// <summary>A rotation as four "R"-format components, the direct-read
    /// channel scale.txt's scale lines use: .NET's round-trip text, which Rust's
    /// correctly-rounded f32 parser reads back to the exact float.</summary>
    private static string RotQuad(Quaternion q) => F(q.X) + " " + F(q.Y) + " " + F(q.Z) + " " + F(q.W);
}