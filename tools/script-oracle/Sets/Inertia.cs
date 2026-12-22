// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// inertia.txt: Q530's six inertia calls (the G18.1 Inertia row), three
// sections on three part states plus the gate's kill:
//
// - root: an actor-less part. The script-oracle harness's scene never holds a
//   physics actor (Scale.cs's physical section records the same), so
//   `osGetInertiaData` answers the pin's computed branch — `SceneObjectGroup.cs`
//   6547-6571: an actor-less part's mass is 0 (`SceneObjectPart.cs`
//   2712-2716, `pa is null ? 0 : pa.Mass`), the mass-weighted centre keeps
//   its zero sum (`SceneObjectGroup.cs` 6515-6546), and the answer is
//   `[0, -AbsolutePosition turned by the conjugate of the root's
//   RotationOffset, <0,0,0>, <0,0,0,0>]` with no scaling
//   (`LSLSystemAPI.cs` 12143-12162's `totalMass > 0` guard false). The
//   stored override is invisible to the read, so every set is proved through
//   the part's stored `PhysicsInertia` field read beside the script's run —
//   the way the scale set reads `part.Scale` — and the clear through the
//   field nulling. The runs interleave: an initial read, the get, each of
//   the five writes with its guard attempts and its field read, the zero
//   rotation's read, the clear's read, and the get again — the last proving
//   the read still answers the computed branch after every write.
// - physical: the same part with PrimFlags.Physics and still no actor, so
//   the pin's read branch tests both the flag and a non-null actor
//   (`SceneObjectGroup.cs` 6547-6552) and answers the computed branch
//   exactly as the root section does — the recording's get lines are the
//   root section's, byte for byte — while a write still stores (the field
//   read), as `SetInertiaData` never consults the flag.
// - linkset: a root and a child, the script in the child. The pin's
//   `m_host?.ParentGroup` is the linked group, so the write lands on the
//   root's field (`RootPart.PhysicsInertia`) and the child's stays null; the
//   recording reads both fields after the run, and the group at `PrimAt`
//   makes the get's centre the root section's.
// - gate: the master switch off (`[OSSL] AllowOSFunctions=false`), the kill
//   the pin's bare `OsslCheck()` throws (`OsslGate.cs` 115-119, the upstream
//   "funtions" typo and all), the script's marker say beside it and the
//   stopped state (the `RunOsDisabled` shape from the format strings set).
//
// The get's said line is the script's own exact text: the list's length and
// every element's `llGetListEntryType` code (2 float, 5 vector, 6 rotation —
// `SlConst.cs` 409-415), the mass and the centre and the inertia through the
// exact F and V text, and the rotation element as its `llRot2Angle` — the
// only LSL read of a list rotation that carries the quaternion's terms, and
// the element is the zero quaternion in every section, so the angle is the
// pin's zero-quaternion angle and no more. The field reads are the harness's
// own .NET round-trip text (`F`/`V`/`Q`, the R format), which parses back to
// the exact float it names.
//
// The runs rezz into the placed part (the harness's RezScriptInto), as the
// scale sections run; the answers are the engine's and the part's.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class InertiaSet : RecordingSet
    {
        public override string Name => "inertia";

        public override string Record(string revision, bool yengine) => RunInertia(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("inertia-get.lsl", InertiaGetScript),
                ("inertia-plain.lsl", InertiaPlainScript),
                ("inertia-box.lsl", InertiaBoxScript),
                ("inertia-sphere.lsl", InertiaSphereScript),
                ("inertia-cylinder.lsl", InertiaCylinderScript),
                ("inertia-zero.lsl", InertiaZeroScript),
                ("inertia-clear.lsl", InertiaClearScript),
                ("inertia-gate.lsl", InertiaGateScript),
            };
    }

    // ── The scripts (Q530) ────────────────────────────────────────────────────

    // The read's formatter: the list's shape and the three readable terms in
    // the script's exact text, the rotation element as its angle.
    private const string InertiaGetHelper =
        "string G()\n{\n"
        + "    list L = osGetInertiaData();\n"
        + "    return (string)llGetListLength(L)\n"
        + "         + \" \" + (string)llGetListEntryType(L, 0)\n"
        + "         + \" \" + (string)llGetListEntryType(L, 1)\n"
        + "         + \" \" + (string)llGetListEntryType(L, 2)\n"
        + "         + \" \" + (string)llGetListEntryType(L, 3)\n"
        + "         + \" \" + F(llList2Float(L, 0))\n"
        + "         + \" \" + V(llList2Vector(L, 1))\n"
        + "         + \" \" + V(llList2Vector(L, 2))\n"
        + "         + \" \" + F(llRot2Angle(llList2Rot(L, 3)));\n}\n\n";

    private const string InertiaIdent = "<0.0,0.0,0.0,1.0>";
    private const string InertiaZeroRot = "<0.0,0.0,0.0,0.0>";

    // The write scripts say nothing: their proof is the field read beside the
    // run. Each good write is followed by its guard attempts, so the field
    // after the run carries the good value only if every guard refused — a
    // guard the pin ran would have stored its own value last.
    private static string InertiaSayScript(string body)
    {
        var sb = new StringBuilder();
        sb.Append("default\n{\n    state_entry()\n    {\n");
        sb.Append(body);
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    // The good call's components are all non-negative — the guard (12795)
    // refuses any negative one, as the first recording's all-negative attempt
    // proved — and its unnormalized rotation <1,0,0,1> is the normalization's
    // proof: the stored rotation is <0.70710677,0,0,0.70710677>, not the
    // argument and not the identity.
    private static string InertiaPlainScript => InertiaSayScript(
        "        osSetInertia(2.0, <1.0,2.0,3.0>, <0.5,0.25,0.125>, <1.0,0.0,0.0,1.0>);\n"
        + "        osSetInertia(-1.0, <0.0,0.0,0.0>, <1.0,1.0,1.0>, " + InertiaIdent + ");\n"
        + "        osSetInertia(1.0, <0.0,0.0,0.0>, <-1.0,1.0,1.0>, " + InertiaIdent + ");\n"
        + "        osSetInertia(1.0, <0.0,0.0,0.0>, <1.0,-1.0,1.0>, " + InertiaIdent + ");\n"
        + "        osSetInertia(1.0, <0.0,0.0,0.0>, <1.0,1.0,-1.0>, " + InertiaIdent + ");\n");

    private static string InertiaBoxScript => InertiaSayScript(
        "        osSetInertiaAsBox(12.0, <2.0,3.0,4.0>, <5.0,6.0,7.0>, " + InertiaIdent + ");\n"
        + "        osSetInertiaAsBox(-5.0, <1.0,1.0,1.0>, <0.0,0.0,0.0>, " + InertiaIdent + ");\n");

    private static string InertiaSphereScript => InertiaSayScript(
        "        osSetInertiaAsSphere(10.0, 0.5, <1.0,1.0,1.0>);\n"
        + "        osSetInertiaAsSphere(-1.0, 1.0, <0.0,0.0,0.0>);\n");

    // The cylinder is the call the row waited on: three floats, the argument
    // block's third slot (Q530's capacity lift).
    private static string InertiaCylinderScript => InertiaSayScript(
        "        osSetInertiaAsCylinder(12.0, 2.0, 4.0, <9.0,9.0,9.0>, " + InertiaIdent + ");\n"
        + "        osSetInertiaAsCylinder(-1.0, 1.0, 1.0, <0.0,0.0,0.0>, " + InertiaIdent + ");\n");

    // The zero quaternion's normalization: `Vector4.Normalize` zeroes a
    // quaternion whose squared length is at most 1e-6 (`Vector4.cs` 184-197),
    // so the stored rotation is <0,0,0,0>, not the identity.
    private static string InertiaZeroScript => InertiaSayScript(
        "        osSetInertia(1.0, <0.0,0.0,0.0>, <1.0,1.0,1.0>, " + InertiaZeroRot + ");\n");

    private static string InertiaClearScript => InertiaSayScript(
        "        osClearInertia();\n");

    private static string InertiaGetScript
    {
        get
        {
            var sb = new StringBuilder(ExactText);
            sb.Append(InertiaGetHelper);
            sb.Append("default\n{\n    state_entry()\n    {\n");
            sb.Append("        llSay(0, \"initial \" + G());\n");
            sb.Append("    }\n}\n");
            return sb.ToString();
        }
    }

    // The gate section's script: a marker say before the call, and the call
    // the kill stops. The say after it never runs.
    private static string InertiaGateScript =>
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osGetInertiaData();\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    private static readonly UUID InertiaGateAsset = new("00000000-0000-0000-0000-000000005300");

    // ── The field reads ───────────────────────────────────────────────────────

    /// <summary>One stored override as its eleven floats, or `none`.</summary>
    private static string InertiaValues(PhysicsInertiaData? inertia) =>
        inertia is null
            ? "none"
            : F(inertia.TotalMass)
              + " " + V(inertia.CenterOfMass)
              + " " + V(inertia.Inertia)
              + " " + Q(inertia.InertiaRotation);

    /// <summary>A `Vector4` as its four round-trip floats, the `V` form.</summary>
    private static string Q(Vector4 v) => F(v.X) + " " + F(v.Y) + " " + F(v.Z) + " " + F(v.W);

    /// <summary>One part's stored override as an `inertia` line.</summary>
    private static string InertiaRead(SceneObjectPart part) => "inertia " + InertiaValues(part.PhysicsInertia);

    // ── The run ───────────────────────────────────────────────────────────────

    /// <summary>
    /// The four sections: the actor-less root's interleaved runs and field
    /// reads, the flagged-but-actor-less part whose reads match the root's,
    /// the linkset child's write landing on the root's field, and the master
    /// switch's kill.
    /// </summary>
    private static string RunInertia(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── root: the actor-less part, every write and its guard ──
        using (var h = InertiaHarness(yengine))
        {
            var part = NewInertiaPart();
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            Line(sb, "section root");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, InertiaRead(part));
            RunInertiaSection(h, sb, part, "get", InertiaGetScript, 1);
            RunInertiaSection(h, sb, part, "plain", InertiaPlainScript, 0);
            Line(sb, InertiaRead(part));
            RunInertiaSection(h, sb, part, "box", InertiaBoxScript, 0);
            Line(sb, InertiaRead(part));
            RunInertiaSection(h, sb, part, "sphere", InertiaSphereScript, 0);
            Line(sb, InertiaRead(part));
            RunInertiaSection(h, sb, part, "cylinder", InertiaCylinderScript, 0);
            Line(sb, InertiaRead(part));
            RunInertiaSection(h, sb, part, "zero", InertiaZeroScript, 0);
            Line(sb, InertiaRead(part));
            RunInertiaSection(h, sb, part, "clear", InertiaClearScript, 0);
            Line(sb, InertiaRead(part));
            RunInertiaSection(h, sb, part, "get", InertiaGetScript, 1);
        }

        // ── physical: the flag without the actor ──
        using (var h = InertiaHarness(yengine))
        {
            var part = NewInertiaPart();
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            // The flag after the part is in the scene, as the scale set's
            // physical section sets it: the scene never sees a physical part
            // here, so no actor is made and the read branch's actor test
            // (`SceneObjectGroup.cs` 6550) fails on the null actor alone.
            part.AddFlag(PrimFlags.Physics);
            Line(sb, "section physical");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, InertiaRead(part));
            RunInertiaSection(h, sb, part, "get", InertiaGetScript, 1);
            RunInertiaSection(h, sb, part, "plain", InertiaPlainScript, 0);
            Line(sb, InertiaRead(part));
            RunInertiaSection(h, sb, part, "get", InertiaGetScript, 1);
        }

        // ── linkset: the child's script writes the root's field ──
        using (var h = InertiaHarness(yengine))
        {
            var root = SceneHelpers.AddSceneObject(h.Scene, "InertiaRoot", Owner);
            var childGroup = SceneHelpers.AddSceneObject(h.Scene, "InertiaChild", Owner);
            var child = childGroup.RootPart;
            root.LinkToGroup(childGroup);
            // OnRezScript resolves the script's host through this very
            // lookup (PhloxEngine.cs), as the scale set's linkset section
            // requires; the group at PrimAt makes the get's centre the root
            // section's, the mass being zero on every part.
            Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
                "the scene does not resolve the child part after linking");
            root.AbsolutePosition = PrimAt;
            Line(sb, "section linkset");
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "inertia " + InertiaValues(root.RootPart.PhysicsInertia));
            Line(sb, "inertia-child " + InertiaValues(child.PhysicsInertia));
            RunInertiaSection(h, sb, child, "get", InertiaGetScript, 1);
            RunInertiaSection(h, sb, child, "plain", InertiaPlainScript, 0);
            Line(sb, "inertia " + InertiaValues(root.RootPart.PhysicsInertia));
            Line(sb, "inertia-child " + InertiaValues(child.PhysicsInertia));
        }

        // ── gate: the master switch off, the kill ──
        RunInertiaGate(sb, yengine);

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the inertia sections: the chat throttle's config the
    /// said runs use and the ChatModule that records every llSay, as the
    /// scale harness is.
    /// </summary>
    private static SchedulerHarness InertiaHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>The sections' part: the default shape at the harness's own
    /// placement, named and keyed as the other sets' are.</summary>
    private static SceneObjectPart NewInertiaPart() =>
        new(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
        };

    /// <summary>
    /// One section run: rez <paramref name="script"/> into <paramref
    /// name="part"/>, pump until it settled on its cases and waits, and write
    /// the run's lines — its name, its script's hash, every line it said and
    /// the queue it left. The run fails loudly unless the script settled.
    /// </summary>
    private static void RunInertiaSection(
        SchedulerHarness h, StringBuilder sb, SceneObjectPart part,
        string name, string script, int says)
    {
        int before = h.SaidOn.Count;
        UUID item = h.RezScriptInto(part, script);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException("the inertia " + name + " script did not settle: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException("the inertia " + name + " script is " + h.RunStateOf(item));
        var runSaid = h.SaidOn.Skip(before).ToList();
        if (runSaid.Count != says)
            throw new InvalidOperationException($"the inertia {name} run said {runSaid.Count} lines, not {says}");
        Line(sb, "run " + name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        foreach (var (channel, message) in runSaid)
        {
            if (channel != 0)
                throw new InvalidOperationException("the inertia " + name + " script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>
    /// The gate section, in the `RunOsDisabled` shape: the master switch off
    /// in the region config, the script's marker say, the kill the bare
    /// `OsslCheck()` throws, the stopped state and the shout it carries.
    /// </summary>
    private static void RunInertiaGate(StringBuilder sb, bool yengine)
    {
        using var h = new SchedulerHarness(
            cfg =>
            {
                cfg.Configs["InWorldz.Phlox"].Set("ChatThrottle", "false");
                cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false");
            },
            withYEngine: yengine);
        RequireEngines(h, yengine);
        UUID item = h.RezScript(InertiaGateScript, InertiaGateAsset);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap))
            throw new InvalidOperationException("the gate script was not killed: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        if (!status.Contains("RunState=Killed") || !status.Contains("GeneralEnable=False"))
            throw new InvalidOperationException("the gate script's status is " + status);
        if (h.IsOnRunQueue(item))
            throw new InvalidOperationException("the gate script is still on the run queue");
        if (h.SaidOn.Count != 2)
            throw new InvalidOperationException($"the gate script said {h.SaidOn.Count} lines, not two");
        var (shoutChannel, shoutMessage) = h.SaidOn[1];
        string expected =
            "Script error: Script " + InertiaGateAsset +
            " encountered a problem and was stopped: OSSL Permission Error: All unsafe OSSL funtions disabled";
        if (shoutChannel != global::Phlox.ScriptEngine.SlConst.DEBUG_CHANNEL || shoutMessage != expected)
            throw new InvalidOperationException("the gate script's shout is " + shoutChannel + " " + shoutMessage);

        Line(sb, "section gate");
        Line(sb, "config AllowOSFunctions=false");
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(InertiaGateScript))));
        Line(sb, "asset " + InertiaGateAsset);
        foreach (var (channel, message) in h.SaidOn)
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        Line(sb, "status " + status);
        Line(sb, "on-run-queue false");
        Line(sb, "queue " + tap.Queue().Count);
    }
}