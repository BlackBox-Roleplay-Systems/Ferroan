// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// ossl-info.txt: Q531's (P4.G18.2) recording — the four bindings' pin
// behavior. Eighteen sections, one harness each, in three groups:
//
// - the engine strings with the Jolt module loaded: "engine-default" (the
//   shipped gate stance — no [OSSL] section, so the master switch is on and
//   the ceiling is the default VeryLow, OsslGate.cs 111-112, and the High
//   function answers the empty string without a throw, LSLSystemAPI.cs
//   11830-11832), "engine-allow" (Allow_osGetPhysicsEngineType = true, the
//   gate's ALL control, OsslGate.cs 146-149) and "engine-threat"
//   (OSFunctionThreatLevel = High, the ceiling the High test needs). Each
//   script says the type, the name and osCheckODE in brackets, so the three
//   gate shapes and the two constants the pin answers are all on the record.
// - the master switch off (AllowOSFunctions = false) on each binding:
//   "disabled-type" (the one non-throwing binding: the script runs on and
//   says the empty answer), and the kills "disabled-name", "disabled-ode"
//   and "disabled-volume" — the bare OsslCheck() (OsslGate.cs 115-119) stops
//   the script with the pin's text, the stop's shout carries the fixed asset
//   on DEBUG_CHANNEL, and the status and run-queue lines record the stop as
//   ossl.txt's disabled section does. "disabled-volume" also records the
//   part's flags around the kill: the write never runs.
// - osVolumeDetect's flag rules, detect on and off (LSLSystemAPI.cs
//   12695-12701, SceneObjectPart.ScriptSetVolumeDetect 5957-5978): the root
//   on and off (on forces phantom, off clears the phantom volume-detect set,
//   two and negative count as on, zero on a fresh part changes nothing), the
//   phantom presets (off keeps a phantom the script never volume-detected,
//   off clears the phantom its own on set), the linkset child (the child's
//   own call runs its UpdatePrimFlags under the ROOT's flags — a physical
//   child loses its physics bit, the root's UsesPhysics going in), the
//   child under a volume-detecting root (the group's IsVolumeDetect guard,
//   5967-5968: nothing runs), the attachment group (the guard, 12699:
//   nothing runs, the script goes on) and the physical root (the flag write
//   runs on it; the capacity re-check and the actor work stay out of the
//   recording, D147). Every section reads the parts' physics, phantom and
//   volume-detect bits before and after the run; the volume-detect bit is
//   the part's own JointLP2P bit (SceneObjectPart.cs 310-312), read through
//   VolumeDetectActive.
//
// The engine strings are the pin's own Jolt module's: every section attaches
// a real JoltScene to the harness scene before its parts are added (the
// faithful order — a region loads its physics before its prims), with
// EngineType and EngineName set the way JoltScene.cs 599-600 sets them, from
// the module's own Name and a fresh JoltPhysicsBackend's Name and Version,
// through the base class's protected setters (PhysicsScene.cs 103-105).
// Initialise never runs — it is where the native loads (JoltScene.cs
// 581-598) — and with the backend null AddPrimShape answers
// PhysicsActor.Null inertly (1257-1262), so no native loads and the actor
// work the pin's flag writes hang off stays out of the recording (D147). The
// two strings are identical at Pin9 (JoltScene.cs 502-503,
// JoltPhysicsBackend.cs 44-45, Name 333), which is the pin the D157 jolt
// tasks build against; the strings the pin answers are the module's own, and
// the recording carries whatever the module reports rather than constants
// typed here.
//
// The nine scripts are the inputs: ossl-info-engine.lsl, the four
// ossl-info-gate-*.lsl, and ossl-info-volume-{1,off,zero,two,neg}.lsl. The
// volume-1 script serves both the kill section and the six sections whose
// gate is on — the same source, the different harness state — and each
// section's script hash line ties it to the file. The Rust compare in
// crates/ferroan-scene/src/frame/tests/ossl_info_replay.rs replays every
// section on the Ferroan frame through the region-start path, and reads the
// flag bits back through the frame.

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class OsslInfoSet : RecordingSet
    {
        public override string Name => "ossl-info";

        public override string Record(string revision, bool yengine) => RunOsslInfo(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("ossl-info-engine.lsl", OsslInfoEngineScript),
                ("ossl-info-gate-type.lsl", OsslInfoGateTypeScript),
                ("ossl-info-gate-name.lsl", OsslInfoGateNameScript),
                ("ossl-info-gate-ode.lsl", OsslInfoGateOdeScript),
                ("ossl-info-volume-1.lsl", OsslInfoVolume1Script),
                ("ossl-info-volume-off.lsl", OsslInfoVolumeOffScript),
                ("ossl-info-volume-zero.lsl", OsslInfoVolumeZeroScript),
                ("ossl-info-volume-two.lsl", OsslInfoVolumeTwoScript),
                ("ossl-info-volume-neg.lsl", OsslInfoVolumeNegScript),
            };
    }

    // ── The scripts (Q531, P4.G18.2) ─────────────────────────────────────────

    // The engine section's script: the three answers in brackets, so an empty
    // string, a kill or a wrong constant all read differently on the record.
    private const string OsslInfoEngineScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"type [\" + osGetPhysicsEngineType() + \"]\");\n"
        + "        llSay(0, \"name [\" + osGetPhysicsEngineName() + \"]\");\n"
        + "        llSay(0, \"ode [\" + (string)osCheckODE() + \"]\");\n"
        + "    }\n}\n";

    // The non-throwing binding under the switch off: the script runs on past
    // the call and says the empty answer (LSLSystemAPI.cs 11830-11832).
    private const string OsslInfoGateTypeScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        string t = osGetPhysicsEngineType();\n"
        + "        llSay(0, \"after [\" + t + \"]\");\n"
        + "    }\n}\n";

    // The three throwing bindings under the switch off: the bare OsslCheck()
    // (11839, 12318, 12697) stops the script; "after" is never said.
    private const string OsslInfoGateNameScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        string n = osGetPhysicsEngineName();\n"
        + "        llSay(0, \"after [\" + n + \"]\");\n"
        + "    }\n}\n";

    private const string OsslInfoGateOdeScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        integer o = osCheckODE();\n"
        + "        llSay(0, \"after [\" + (string)o + \"]\");\n"
        + "    }\n}\n";

    // The volume scripts: one call (1, 2, -1, 0) or the on-then-off pair
    // between the two marker says. `detect != 0` (12700) is why 2 and -1 are
    // the on cases.
    private const string OsslInfoVolume1Script =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osVolumeDetect(1);\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    private const string OsslInfoVolumeOffScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osVolumeDetect(1);\n"
        + "        osVolumeDetect(0);\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    private const string OsslInfoVolumeZeroScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osVolumeDetect(0);\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    private const string OsslInfoVolumeTwoScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osVolumeDetect(2);\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    private const string OsslInfoVolumeNegScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"before\");\n"
        + "        osVolumeDetect(-1);\n"
        + "        llSay(0, \"after\");\n"
        + "    }\n}\n";

    // The three kill assets, one per killing section: the stop's shout
    // carries the asset key (the ossl.txt disabled section's), so each kill
    // rezzes with its own fixed id.
    private static readonly UUID OsslInfoKillNameAsset = new("00000000-0000-0000-0000-000005310001");
    private static readonly UUID OsslInfoKillOdeAsset = new("00000000-0000-0000-0000-000005310002");
    private static readonly UUID OsslInfoKillVolumeAsset = new("00000000-0000-0000-0000-000005310003");

    // The gate configurations the sections run under.
    private static void OsslInfoSwitchOff(IConfigSource cfg)
        => cfg.AddConfig("OSSL").Set("AllowOSFunctions", "false");

    private static void OsslInfoAllowType(IConfigSource cfg)
        => cfg.AddConfig("OSSL").Set("Allow_osGetPhysicsEngineType", "true");

    private static void OsslInfoThreatHigh(IConfigSource cfg)
        => cfg.AddConfig("OSSL").Set("OSFunctionThreatLevel", "High");

    // ── The run ─────────────────────────────────────────────────────────────

    private static string RunOsslInfo(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── engine-default: the shipped stance. The first harness also
        // carries the recording's engine and physics lines: the module the
        // sections attach, by its own type name.
        using (var h = OsslInfoHarness(yengine, null))
        {
            Line(sb, "engine " + h.Engine.Name);
            Line(sb, "physics " + AttachJoltScene(h).GetType().Name);
            var (_, part) = AddInfoPart(h, 0);
            RunSaysSection(sb, h, "engine-default", part, OsslInfoEngineScript, 3);
        }

        // ── engine-allow: the function's Allow line answers ALL (OsslGate.cs
        // 146-149), so the High test passes and the type is the engine's.
        using (var h = OsslInfoHarness(yengine, OsslInfoAllowType))
        {
            AttachJoltScene(h);
            var (_, part) = AddInfoPart(h, 0);
            RunSaysSection(sb, h, "engine-allow", part, OsslInfoEngineScript, 3);
        }

        // ── engine-threat: the ceiling the High test needs; with it the type
        // is the engine's under the default THREATLEVEL control.
        using (var h = OsslInfoHarness(yengine, OsslInfoThreatHigh))
        {
            AttachJoltScene(h);
            var (_, part) = AddInfoPart(h, 0);
            RunSaysSection(sb, h, "engine-threat", part, OsslInfoEngineScript, 3);
        }

        // ── disabled-type: the master switch off. The one non-throwing
        // binding: the script runs on and says the empty answer.
        using (var h = OsslInfoHarness(yengine, OsslInfoSwitchOff))
        {
            AttachJoltScene(h);
            var (_, part) = AddInfoPart(h, 0);
            RunSaysSection(sb, h, "disabled-type", part, OsslInfoGateTypeScript, 2);
        }

        // ── disabled-name and disabled-ode: the bare OsslCheck() kills.
        using (var h = OsslInfoHarness(yengine, OsslInfoSwitchOff))
        {
            AttachJoltScene(h);
            RunKillSection(sb, h, "disabled-name", OsslInfoGateNameScript, OsslInfoKillNameAsset, null);
        }
        using (var h = OsslInfoHarness(yengine, OsslInfoSwitchOff))
        {
            AttachJoltScene(h);
            RunKillSection(sb, h, "disabled-ode", OsslInfoGateOdeScript, OsslInfoKillOdeAsset, null);
        }

        // ── disabled-volume: the kill before the write — the part's flags
        // stand as they stood.
        using (var h = OsslInfoHarness(yengine, OsslInfoSwitchOff))
        {
            AttachJoltScene(h);
            RunKillSection(sb, h, "disabled-volume", OsslInfoVolume1Script, OsslInfoKillVolumeAsset, h.Prim);
        }

        // ── volume-root-on: the root's call runs the group's UpdateFlags
        // (SceneObjectGroup.cs 3621, 5376) over the one part: volume-detect
        // on forces phantom (SceneObjectPart.cs 4946-4951).
        using (var h = OsslInfoHarness(yengine, null))
        {
            AttachJoltScene(h);
            var (_, part) = AddInfoPart(h, 0);
            RunSaysSection(sb, h, "volume-root-on", part, OsslInfoVolume1Script, 2, ("root", part));
        }

        // ── volume-root-off: the on-then-off pair; off clears the phantom
        // its own on set (wasVD, 4952-4953).
        using (var h = OsslInfoHarness(yengine, null))
        {
            AttachJoltScene(h);
            var (_, part) = AddInfoPart(h, 0);
            RunSaysSection(sb, h, "volume-root-off", part, OsslInfoVolumeOffScript, 2, ("root", part));
        }

        // ── volume-off-keeps-phantom: zero on a phantom part the script
        // never volume-detected — all four flags stand, UpdatePrimFlags
        // early-returns (4936-4940) and the phantom is kept.
        using (var h = OsslInfoHarness(yengine, null))
        {
            AttachJoltScene(h);
            var (_, part) = AddInfoPart(h, PrimFlags.Phantom);
            RunSaysSection(sb, h, "volume-off-keeps-phantom", part, OsslInfoVolumeZeroScript, 2, ("root", part));
        }

        // ── volume-off-clears-phantom: the pair on a phantom part — the off
        // clears the phantom its own on set.
        using (var h = OsslInfoHarness(yengine, null))
        {
            AttachJoltScene(h);
            var (_, part) = AddInfoPart(h, PrimFlags.Phantom);
            RunSaysSection(sb, h, "volume-off-clears-phantom", part, OsslInfoVolumeOffScript, 2, ("root", part));
        }

        // ── volume-two and volume-neg: `detect != 0` (12700) makes both on
        // cases.
        using (var h = OsslInfoHarness(yengine, null))
        {
            AttachJoltScene(h);
            var (_, part) = AddInfoPart(h, 0);
            RunSaysSection(sb, h, "volume-two", part, OsslInfoVolumeTwoScript, 2, ("root", part));
        }
        using (var h = OsslInfoHarness(yengine, null))
        {
            AttachJoltScene(h);
            var (_, part) = AddInfoPart(h, 0);
            RunSaysSection(sb, h, "volume-neg", part, OsslInfoVolumeNegScript, 2, ("root", part));
        }

        // ── volume-zero: zero on a fresh part — nothing changes.
        using (var h = OsslInfoHarness(yengine, null))
        {
            AttachJoltScene(h);
            var (_, part) = AddInfoPart(h, 0);
            RunSaysSection(sb, h, "volume-zero", part, OsslInfoVolumeZeroScript, 2, ("root", part));
        }

        // ── volume-child: the script in a physical child of a non-physical
        // root. The child's call runs its own UpdatePrimFlags under the
        // group's flags — the ROOT's UsesPhysics, IsPhantom (SceneObjectGroup.
        // cs 498-527, read at SceneObjectPart.cs 5970-5977) — so the child
        // takes the root's non-physical state: its own physics bit goes, and
        // volume-detect forces its phantom. The root stands as it stood.
        using (var h = OsslInfoHarness(yengine, null))
        {
            AttachJoltScene(h);
            var (root, _, child) = AddInfoLinkset(h);
            child.AddFlag(PrimFlags.Physics);
            RunSaysSection(sb, h, "volume-child", child, OsslInfoVolume1Script, 2,
                ("root", root.RootPart), ("child", child));
        }

        // ── volume-child-rootvd: the group's volume-detect on (the root's
        // bit, set directly — the state a linkset in this shape is left in
        // when a child joins a volume-detecting group), the child's own bit
        // not. The child's call is the guard's no-op (5967-5968): nothing
        // runs on either part.
        using (var h = OsslInfoHarness(yengine, null))
        {
            AttachJoltScene(h);
            var (root, rootPart, child) = AddInfoLinkset(h);
            rootPart.VolumeDetectActive = true;
            RunSaysSection(sb, h, "volume-child-rootvd", child, OsslInfoVolume1Script, 2,
                ("root", rootPart), ("child", child));
        }

        // ── volume-attachment: the guard at 12699 — the attachment group's
        // call runs nothing, and the script goes on.
        using (var h = OsslInfoHarness(yengine, null))
        {
            AttachJoltScene(h);
            var (group, part) = AddInfoPart(h, 0);
            group.IsAttachment = true;
            RunSaysSection(sb, h, "volume-attachment", part, OsslInfoVolume1Script, 2, ("root", part));
        }

        // ── volume-physical-root: the root's call on a physical root. The
        // flag write runs (osVolumeDetect has no physical-prim no-op, unlike
        // llSetScale's); the UpdatePartFlags capacity re-check passes at one
        // part (5408-5437) and the actor work stays out of the recording
        // (D147).
        using (var h = OsslInfoHarness(yengine, null))
        {
            AttachJoltScene(h);
            var (_, part) = AddInfoPart(h, PrimFlags.Physics);
            RunSaysSection(sb, h, "volume-physical-root", part, OsslInfoVolume1Script, 2, ("root", part));
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the ossl-info sections: the ChatModule that records every
    /// llSay, and the section's [OSSL] lines, when it names any. The engine
    /// name is required to be the recording's.
    /// </summary>
    private static SchedulerHarness OsslInfoHarness(bool yengine, Action<IConfigSource> ossl)
    {
        var h = new SchedulerHarness(cfg =>
        {
            cfg.AddConfig("Chat");
            ossl?.Invoke(cfg);
        }, withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        Require(h.Engine.Name == "InWorldz.Phlox", "the engine is " + h.Engine.Name);
        return h;
    }

    /// <summary>
    /// The pin's own Jolt module, attached to the harness scene: a real
    /// JoltScene with EngineType and EngineName set the way JoltScene.cs
    /// 599-600 sets them — the module's own Name and a fresh backend's Name
    /// and Version — through the base's protected setters. Initialise never
    /// runs (it is the native's load point, 581-598), and with the backend
    /// null AddPrimShape answers PhysicsActor.Null inertly (1257-1262).
    /// </summary>
    private static OpenSim.Region.PhysicsModules.Jolt.JoltScene AttachJoltScene(SchedulerHarness h)
    {
        var jolt = new OpenSim.Region.PhysicsModules.Jolt.JoltScene();
        var backend = new OpenSim.Region.PhysicsModules.Jolt.Backend.JoltPhysicsBackend();
        var baseType = typeof(OpenSim.Region.PhysicsModules.SharedBase.PhysicsScene);
        baseType.GetProperty("EngineType")!.GetSetMethod(true)!.Invoke(jolt, new object[] { jolt.Name });
        baseType.GetProperty("EngineName")!.GetSetMethod(true)!
            .Invoke(jolt, new object[] { backend.Name + " " + backend.Version });
        h.Scene.PhysicsScene = jolt;
        return jolt;
    }

    /// <summary>
    /// One owned part for a section, added to the scene after the Jolt scene
    /// is attached (the faithful order) and flagged as the section names. The
    /// flags land after the add, as the pin's own flag tests set them (the
    /// scale sections): the scene never sees the part as physical at add
    /// time, so no actor is made there.
    /// </summary>
    private static (SceneObjectGroup Group, SceneObjectPart Part) AddInfoPart(SchedulerHarness h, PrimFlags flags)
    {
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
        };
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        group.AbsolutePosition = PrimAt;
        if (flags != 0)
        {
            part.AddFlag(flags);
        }
        return (group, part);
    }

    /// <summary>
    /// A root and a child, linked, the scene resolving the child (the scale
    /// sections' Require: OnRezScript resolves the script's host through this
    /// lookup, and a child the scene no longer resolves would rez into a null
    /// host).
    /// </summary>
    private static (SceneObjectGroup Root, SceneObjectPart RootPart, SceneObjectPart Child) AddInfoLinkset(SchedulerHarness h)
    {
        var root = SceneHelpers.AddSceneObject(h.Scene, "OsslInfoRoot", Owner);
        var childGroup = SceneHelpers.AddSceneObject(h.Scene, "OsslInfoChild", Owner);
        var child = childGroup.RootPart;
        root.LinkToGroup(childGroup);
        Require(h.Scene.GetSceneObjectPart(child.LocalId) != null,
            "the scene does not resolve the child part after linking");
        return (root, root.RootPart, child);
    }

    /// <summary>One part's three flag bits as the recording's flags lines carry them.</summary>
    private static string FlagText(SceneObjectPart part)
        => "physics=" + ((part.Flags & PrimFlags.Physics) != 0 ? 1 : 0)
         + " phantom=" + ((part.Flags & PrimFlags.Phantom) != 0 ? 1 : 0)
         + " volume=" + (part.VolumeDetectActive ? 1 : 0);

    /// <summary>
    /// One section that finishes: the flag reads before, the rez of
    /// <paramref name="script"/> into <paramref name="part"/>, the pump until
    /// it said <paramref name="sayCount"/> lines and waits, the says, the
    /// flag reads after, the run state and the queue — as the scale sections'
    /// run does. The run fails loudly unless the script settled on every
    /// line, so a kill where a finish belongs stops the recording.
    /// </summary>
    private static void RunSaysSection(
        StringBuilder sb,
        SchedulerHarness h,
        string name,
        SceneObjectPart part,
        string script,
        int sayCount,
        params (string What, SceneObjectPart Part)[] flagParts)
    {
        var before = flagParts.Select(entry => (entry.What, Text: FlagText(entry.Part))).ToArray();
        UUID item = h.RezScriptInto(part, script);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.SaidOn.Count >= sayCount && h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException($"the {name} section's script did not say every line: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException($"the {name} section's script is " + h.RunStateOf(item));
        if (h.SaidOn.Count != sayCount)
            throw new InvalidOperationException($"the {name} section said {h.SaidOn.Count} lines, not {sayCount}");
        Line(sb, "section " + name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        foreach (var entry in before)
        {
            Line(sb, "flags " + entry.What + " before " + entry.Text);
        }
        foreach (var (channel, message) in h.SaidOn)
        {
            if (channel != 0)
                throw new InvalidOperationException($"the {name} section said on channel {channel}");
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        foreach (var entry in flagParts)
        {
            Line(sb, "flags " + entry.What + " after " + FlagText(entry.Part));
        }
        Line(sb, "run-state " + h.RunStateOf(item));
        Line(sb, "queue " + tap.Queue().Count);
    }

    /// <summary>
    /// One killing section, as ossl.txt's disabled section runs: the rez with
    /// the fixed asset (the stop's shout carries it), the pump to the kill,
    /// the status and run-queue lines, the two says — the marker and the
    /// shout on DEBUG_CHANNEL — and, when <paramref name="flagPart"/> is
    /// named, the part's flags around the kill: the write never runs.
    /// </summary>
    private static void RunKillSection(
        StringBuilder sb,
        SchedulerHarness h,
        string name,
        string script,
        UUID asset,
        SceneObjectPart? flagPart)
    {
        string? before = flagPart is null ? null : FlagText(flagPart);
        UUID item = h.RezScript(script, asset);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Killed", Cap))
            throw new InvalidOperationException($"the {name} section's script was not killed: " + h.Diagnose(item));
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        string status = h.StatusOf(item);
        if (!status.Contains("RunState=Killed") || !status.Contains("GeneralEnable=False"))
            throw new InvalidOperationException($"the {name} section's script's status is " + status);
        bool onRunQueue = h.IsOnRunQueue(item);
        if (onRunQueue)
            throw new InvalidOperationException($"the {name} section's script is still on the run queue");
        if (h.SaidOn.Count != 2)
            throw new InvalidOperationException($"the {name} section said {h.SaidOn.Count} lines, not two");
        if (h.SaidOn[0].Channel != 0 || h.SaidOn[0].Message != "before")
            throw new InvalidOperationException($"the {name} section's first say is " + h.SaidOn[0].Message);
        if (h.SaidOn[1].Channel != DebugChannel)
            throw new InvalidOperationException("the stop shout is on channel " + h.SaidOn[1].Channel);
        Line(sb, "section " + name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        Line(sb, "asset " + asset);
        if (before is not null)
        {
            Line(sb, "flags root before " + before);
        }
        foreach (var (channel, message) in h.SaidOn)
        {
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        if (flagPart is not null)
        {
            Line(sb, "flags root after " + FlagText(flagPart));
        }
        Line(sb, "status " + status);
        Line(sb, "on-run-queue " + (onRunQueue ? "true" : "false"));
    }
}
