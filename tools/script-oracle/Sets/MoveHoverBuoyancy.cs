// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// move-hover-buoyancy.txt: Q466a's (P4.G8.3a) recording — the six script
// calls that drive a placed body (llMoveToTarget, llStopMoveToTarget,
// llSetBuoyancy, llSetHoverHeight, llStopHover, llGroundRepel) on the pin at
// 7dbaf74dd6. The LSL bodies are Phlox.ScriptEngine/LSLSystemAPI.cs 2350-2429:
// the move pair into SceneObjectGroup.MoveToTarget (3663-3696) and
// StopMoveToTarget (3698-3720), the hover trio into the part's
// SetHoverHeight (2773-2776) and StopHover (2778-2781) and on to the group's
// SetHoverHeight (3866-3911), and llSetBuoyancy into
// SceneObjectPart.SetBuoyancy (3776-3779) and the Buoyancy property
// (1730-1758). Sets/Targets.cs and entries/targets.md reserve these six for
// this set.
//
// Two sections, each its own harness. The two run one script text — the
// Inputs entry below names it once — so the sections' only difference is the
// part they run on, and both `script` lines carry the same hash.
//
// - physical: the part carries the PrimFlags.Physics bit. The rez path
//   reaches the framework's ApplyPhysics through AttachToScene
//   (SceneGraph.cs 489), and the harness's basic module answers an actor for
//   every rezzed part — a BasicPhysicsPrim whose every PID write is absorbed
//   (setters that return). The pin's own hover test therefore replaces the
//   actor with a stand-in that records the members and the order they are set
//   in (SceneObjectHoverRepelTests.cs 26-48's Recorder over NullPhysicsActor),
//   and so does this section: after the rez, part.PhysActor is a
//   MoveHoverBuoyancyRecorder, and every write the root actor takes lands in
//   an ordered log with its value. The log is the write shapes: the
//   move-to-target arm's PIDTarget, PIDTau and PIDActive = true
//   (3689-3691), the stop's PIDActive = false alone (3713-3715), the nonzero
//   hover's five writes — height, type, tau, repel, then active true
//   (3897-3904) — and the zero height's PIDHoverActive = false alone
//   (3905-3908). The eighteen marker says prove each call answered the
//   binding's void without an error and the script ran on past it.
//
//   What the script walks is the whole guard and store surface: an arm, a
//   replacement, two silent fails (tau 0 and a NaN tau — `tau > 0` at 3665
//   is false for both and an earlier target stays), an outside target whose X
//   and Y Math.Clamp to [0, size - 0.01] while Z passes untouched
//   (2354-2358: -5 to 0, 300 to 255.99, -3 stays -3 — the harness carries one
//   region and no grid answer past it, so RegionExistsAt (2248-2255) answers
//   false there and every outside target clamps, the answer the Ferroan frame
//   gives with no grid client at all), an inside target kept as it came, a
//   stop and a re-arm, the hover's Ground and GroundAndWater forms,
//   llGroundRepel's repel flag, a plain hover clearing the repel a previous
//   call set (the remember takes this call's own flag, 3885-3891),
//   llStopHover's zero height clearing only the active flag and leaving the
//   remembered height, type, tau and repel (3885-3892 skips the remember), a
//   zero-height llGroundRepel the same, and the buoyancy: finite, an
//   out-of-range finite (-2.0 stores — the range and finiteness refusals sit
//   downstream at the engine boundary, not on this path), and a NaN made at
//   run time by llSqrt(-1.0) because the compiler refuses the infinity
//   literals (TB309, as expr.txt records).
//
//   The group's remembered fields are read back after the run by reflection —
//   m_scriptMoveActive, m_scriptMoveTarget and m_scriptMoveTau (4864-4866)
//   and m_scriptHoverActive, Height, Type, Tau and Repel (4867-4871), the
//   DamageHealth.cs 404 and AgentInfo.cs 581 precedent — and they witness
//   what survives: a stop clears the active flag and leaves the target and
//   tau, and a zero-height hover leaves the remembered fields. The part's
//   public Buoyancy getter (the root's m_buoyancy, 1730-1737) is the
//   buoyancy store's read-back.
//
// - nonphys: the part carries the Phantom bit instead, which is the
//   framework's own actor-null path — ApplyPhysics's condition (2356) refuses
//   a phantom that is not physical and the else branch nulls the actor
//   (2365). The harness's basic module would answer an absorbing
//   BasicPhysicsPrim for a plain non-physical part, so the phantom is the
//   harness's honest actor-null part, and it is what a real region gives a
//   part its engine holds no body for. The three guard families answer
//   differently and the recording says all three: the hover trio's LSL guard
//   (2408, 2417, 2424) returns on the null actor and nothing is remembered,
//   the move pair passes its own LSL guard (2352, 2365) but the group's
//   `pa is not null` (3680, 3713) swallows the remember, and llSetBuoyancy
//   still stores — the property's m_buoyancy store (1756) runs whatever the
//   actor holds. Every marker says, the run holds no write lines, the
//   remembered fields stay at their defaults and the buoyancy stores.
//
// Every float in this file is hex bits, eight lowercase digits, as the
// rot-first bits run's writer does (Program.cs 706-712): the compare on the
// Rust side is exact and never rides a decimal round trip. The two run-time
// NaNs — llSqrt(-1.0) as a tau and as a buoyancy — are the sign-set NaN the
// hardware sqrt answers, 0xffc00000 on x86-64 (ExprBits.cs 33-35), so the
// recording's second line is `platform` and the tool guards this file on any
// host whose answer differs (`PlatformRecorded`, the ExprBits precedent).
//
// Not recorded here: the attachment branches of the six calls (the wearer's
// presence needs the avatar stack, which Targets.cs leaves to P3.26/Q174 and
// this row's plan leaves the same), the IsDeleted guard on llSetBuoyancy
// (2402) — no set deletes a group mid-run — and the child-to-root buoyancy
// route (SceneObjectPart.cs 1738-1746), which needs a linkset this tool has
// never built. All three have Ferroan counterparts the frame and host tests
// carry.
//
// The Rust compare is crates/ferroan-scene/src/frame/tests/
// move_hover_buoyancy_replay.rs: it replays each section through the
// region-start path on a frame whose worker runs, and compares every said
// line, the ordered write log against the frame's forwarded records (the
// Arm/Disarm and Set/Clear shapes), the remembered fields against the stored
// move and hover state and the stored buoyancy.

using OpenSim.Region.PhysicsModules.SharedBase;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class MoveHoverBuoyancySet : RecordingSet
    {
        public override string Name => "move-hover-buoyancy";

        public override string Record(string revision, bool yengine) =>
            RunMoveHoverBuoyancy(revision, yengine);

        // The recording carries the sqrt-made NaN's bits — the buoyancy write
        // and the two `state buoyancy` lines — and the hardware sqrt's NaN sign
        // is the platform's and the .NET build's (ExprBits.cs 22-24), so the
        // second line names the platform and the tool guards the file on any
        // other host.
        public override bool PlatformRecorded => true;

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("move-hover-buoyancy.lsl", MoveHoverBuoyancyScript),
            };
    }

    // ── The section's facts ───────────────────────────────────────────────────

    /// <summary>
    /// Where the part starts: the same round, binary-exact point inside the
    /// test region every other scene set uses, so no call in the script reads
    /// a position the region has to move first.
    /// </summary>
    private static readonly Vector3 MoveHoverBuoyancyAt = new(100f, 100f, 20f);

    /// <summary>
    /// The extra pump window after the run settles, as the targets run's: a
    /// line that comes late is recorded, and an overshoot fails the count.
    /// </summary>
    private static readonly TimeSpan MoveHoverBuoyancyExtraWindow = TimeSpan.FromMilliseconds(500);

    /// <summary>
    /// One section's live pieces: the harness, the group, the root part, the
    /// recorder the physical section injects (null for the nonphys section),
    /// the rezzed script's item and its event tap.
    /// </summary>
    private sealed record MoveHoverBuoyancySection(
        SchedulerHarness H,
        SceneObjectGroup Group,
        SceneObjectPart Part,
        MoveHoverBuoyancyRecorder Recorder,
        UUID Item,
        EventTap Tap) : IDisposable
    {
        public void Dispose() => H.Dispose();
    }

    /// <summary>
    /// A stand-in root actor over the pin's own NullPhysicsActor, recording
    /// every PID and buoyancy write in order with its value — the shape
    /// SceneObjectHoverRepelTests.cs's Recorder rides, widened to the move
    /// members and the buoyancy. The base absorbs what this does not override;
    /// the group's call path touches only these.
    /// </summary>
    private sealed class MoveHoverBuoyancyRecorder : NullPhysicsActor
    {
        public readonly List<string> Calls = new();

        private bool m_pidActive;
        private bool m_hoverActive;
        private float m_buoyancy;

        public override Vector3 PIDTarget
        {
            set
            {
                Calls.Add(
                    "PIDTarget "
                    + MoveHoverBuoyancyBits(value.X)
                    + " " + MoveHoverBuoyancyBits(value.Y)
                    + " " + MoveHoverBuoyancyBits(value.Z));
            }
        }

        public override float PIDTau
        {
            set => Calls.Add("PIDTau " + MoveHoverBuoyancyBits(value));
        }

        public override bool PIDActive
        {
            get => m_pidActive;
            set
            {
                m_pidActive = value;
                Calls.Add("PIDActive " + (value ? "true" : "false"));
            }
        }

        public override float PIDHoverHeight
        {
            set => Calls.Add("PIDHoverHeight " + MoveHoverBuoyancyBits(value));
        }

        public override PIDHoverType PIDHoverType
        {
            set => Calls.Add("PIDHoverType " + ((int)value).ToString(CultureInfo.InvariantCulture));
        }

        public override float PIDHoverTau
        {
            set => Calls.Add("PIDHoverTau " + MoveHoverBuoyancyBits(value));
        }

        public override bool PIDHoverRepel
        {
            set => Calls.Add("PIDHoverRepel " + (value ? "true" : "false"));
        }

        public override bool PIDHoverActive
        {
            get => m_hoverActive;
            set
            {
                m_hoverActive = value;
                Calls.Add("PIDHoverActive " + (value ? "true" : "false"));
            }
        }

        public override float Buoyancy
        {
            get => m_buoyancy;
            set
            {
                m_buoyancy = value;
                Calls.Add("Buoyancy " + MoveHoverBuoyancyBits(value));
            }
        }
    }

    /// <summary>
    /// The one script both sections run: eighteen calls in the order the file
    /// header walks, each answered by a marker say so the recording carries
    /// every call's return. The NaN tau and the NaN buoyancy are made at run
    /// time (llSqrt(-1.0)) because the compiler refuses the infinity literals
    /// (TB309), and every zero float literal is +0.0 so the constant pool's
    /// sign dedup (TB310) has nothing to fold.
    /// </summary>
    private const string MoveHoverBuoyancyScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llMoveToTarget(<100.0,100.0,20.0>, 2.0);\n        llSay(0, \"m1\");\n"
        + "        llMoveToTarget(<130.0,128.0,40.0>, 1.5);\n        llSay(0, \"m2\");\n"
        + "        llMoveToTarget(<10.0,10.0,10.0>, 0.0);\n        llSay(0, \"m3\");\n"
        + "        llMoveToTarget(<10.0,10.0,10.0>, llSqrt(-1.0));\n        llSay(0, \"m4\");\n"
        + "        llMoveToTarget(<-5.0,300.0,-3.0>, 1.0);\n        llSay(0, \"m5\");\n"
        + "        llMoveToTarget(<50.0,60.0,70.0>, 0.5);\n        llSay(0, \"m6\");\n"
        + "        llStopMoveToTarget();\n        llSay(0, \"s1\");\n"
        + "        llMoveToTarget(<200.0,100.0,30.0>, 1.25);\n        llSay(0, \"m7\");\n"
        + "        llSetHoverHeight(3.0, 0, 1.0);\n        llSay(0, \"h1\");\n"
        + "        llSetHoverHeight(5.0, 1, 2.0);\n        llSay(0, \"h2\");\n"
        + "        llGroundRepel(6.0, 1, 0.7);\n        llSay(0, \"g1\");\n"
        + "        llSetHoverHeight(4.0, 0, 0.5);\n        llSay(0, \"h3\");\n"
        + "        llStopHover();\n        llSay(0, \"s2\");\n"
        + "        llGroundRepel(0.0, 0, 0.0);\n        llSay(0, \"g2\");\n"
        + "        llSetHoverHeight(2.5, 1, 0.9);\n        llSay(0, \"h4\");\n"
        + "        llSetBuoyancy(0.5);\n        llSay(0, \"b1\");\n"
        + "        llSetBuoyancy(-2.0);\n        llSay(0, \"b2\");\n"
        + "        llSetBuoyancy(llSqrt(-1.0));\n        llSay(0, \"b3\");\n"
        + "    }\n}\n";

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunMoveHoverBuoyancy(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "platform " + HostPlatform());

        // ── physical: the full guard and store surface on a recording actor ──
        using (var s = MakeMoveHoverBuoyancySection(yengine, physical: true))
        {
            Line(sb, "section physical");
            Line(sb, "engine " + s.H.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(MoveHoverBuoyancyScript))));
            PumpMoveHoverBuoyancyTo(s, 18);
            WriteMoveHoverBuoyancySlice(sb, s);
            Require(s.Recorder is not null, "the physical section holds no recorder");
            foreach (string write in s.Recorder.Calls)
            {
                Line(sb, "write " + write);
            }
            WriteMoveHoverBuoyancyState(sb, s);
            Line(sb, "queue " + s.Tap.Queue().Count);
        }

        // ── nonphys: the actor-null guards on the framework's own path ──
        using (var s = MakeMoveHoverBuoyancySection(yengine, physical: false))
        {
            Line(sb, "section nonphys");
            Line(sb, "engine " + s.H.Engine.Name);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(MoveHoverBuoyancyScript))));
            Require(s.Part.PhysActor is null, "the nonphys part holds an actor");
            PumpMoveHoverBuoyancyTo(s, 18);
            WriteMoveHoverBuoyancySlice(sb, s);
            Require(s.Recorder is null, "the nonphys section holds a recorder");
            WriteMoveHoverBuoyancyState(sb, s);
            Line(sb, "queue " + s.Tap.Queue().Count);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A section's harness and part: the chat config and the ChatModule that
    /// records every llSay, the id counter pinned before anything below is
    /// created (Damage.cs 118-122's precedent — the pin seeds it from
    /// Random.Shared, Scene.cs 870, over the field's declared 720000 at
    /// SceneBase.cs 104), the part flagged Physics or Phantom before the rez
    /// so the framework's ApplyPhysics (2335) answers an actor for the first
    /// and nulls it for the second, the root at its start position and the
    /// identity, the physical section's recorder over the basic module's stub
    /// actor, and the script's own item — RezScriptInto draws a fresh asset
    /// and item id, so no two sections share a bytecode key.
    /// </summary>
    private static MoveHoverBuoyancySection MakeMoveHoverBuoyancySection(bool yengine, bool physical)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        typeof(SceneBase)
            .GetField("m_lastAllocatedLocalId", BindingFlags.NonPublic | BindingFlags.Instance)!
            .SetValue(h.Scene, 720000);
        var part = new SceneObjectPart(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = PrimName,
            UUID = Source,
            Scale = Vector3.One,
        };
        part.AddFlag(physical ? PrimFlags.Physics : PrimFlags.Phantom);
        var group = new SceneObjectGroup(part);
        h.Scene.AddNewSceneObject(group, false);
        // The part and not the group: the group's setter starts a crossing and
        // returns without setting outside the region (SceneObjectGroup.cs
        // 938-955); no call below reads the position, and the part is where
        // the actor lives.
        part.GroupPosition = MoveHoverBuoyancyAt;
        MoveHoverBuoyancyRecorder recorder = null;
        if (physical)
        {
            recorder = new MoveHoverBuoyancyRecorder();
            part.PhysActor = recorder;
        }
        UUID item = h.RezScriptInto(part, MoveHoverBuoyancyScript);
        var tap = new EventTap(h, item);
        return new MoveHoverBuoyancySection(h, group, part, recorder, item, tap);
    }

    /// <summary>
    /// Pumps until the run said every marker and settled, then a fixed window,
    /// then the exact count: an undershoot stops at the cap, and an overshoot —
    /// an event the design does not expect — fails here naming the count it
    /// found.
    /// </summary>
    private static void PumpMoveHoverBuoyancyTo(MoveHoverBuoyancySection s, int want)
    {
        var h = s.H;
        if (!s.Tap.PumpUntil(() => h.SaidOn.Count >= want && h.RunStateOf(s.Item) == "Waiting", Cap))
            throw new InvalidOperationException(
                $"the move-hover-buoyancy script did not settle at {want} says: " + h.Diagnose(s.Item));
        s.Tap.PumpFor(MoveHoverBuoyancyExtraWindow);
        if (h.RunStateOf(s.Item) != "Waiting")
            throw new InvalidOperationException("the move-hover-buoyancy script is " + h.RunStateOf(s.Item));
        if (h.SaidOn.Count != want)
            throw new InvalidOperationException(
                $"the move-hover-buoyancy run said {h.SaidOn.Count} lines at a phase that expects {want}");
    }

    /// <summary>
    /// The said lines, each one on channel 0, as hex — the writer
    /// <see cref="AppendSaidCases"/> uses, so the recording's markers are the
    /// same bytes the float sets' cases are.
    /// </summary>
    private static void WriteMoveHoverBuoyancySlice(StringBuilder sb, MoveHoverBuoyancySection s)
    {
        foreach (var (channel, message) in s.H.SaidOn)
        {
            if (channel != 0)
                throw new InvalidOperationException("the move-hover-buoyancy script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }

    /// <summary>
    /// The section's stored state after its run: the group's remembered move
    /// and hover fields read back by reflection — what survives a stop and a
    /// zero-height hover — and the part's stored buoyancy through its public
    /// getter. Every float as hex bits.
    /// </summary>
    private static void WriteMoveHoverBuoyancyState(StringBuilder sb, MoveHoverBuoyancySection s)
    {
        bool moveActive = (bool)MoveHoverBuoyancyField(s.Group, "m_scriptMoveActive");
        Vector3 moveTarget = (Vector3)MoveHoverBuoyancyField(s.Group, "m_scriptMoveTarget");
        float moveTau = (float)MoveHoverBuoyancyField(s.Group, "m_scriptMoveTau");
        Line(
            sb,
            "state move " + (moveActive ? "true" : "false")
            + " " + MoveHoverBuoyancyBits(moveTarget.X)
            + " " + MoveHoverBuoyancyBits(moveTarget.Y)
            + " " + MoveHoverBuoyancyBits(moveTarget.Z)
            + " " + MoveHoverBuoyancyBits(moveTau));

        bool hoverActive = (bool)MoveHoverBuoyancyField(s.Group, "m_scriptHoverActive");
        float hoverHeight = (float)MoveHoverBuoyancyField(s.Group, "m_scriptHoverHeight");
        PIDHoverType hoverType = (PIDHoverType)MoveHoverBuoyancyField(s.Group, "m_scriptHoverType");
        float hoverTau = (float)MoveHoverBuoyancyField(s.Group, "m_scriptHoverTau");
        bool hoverRepel = (bool)MoveHoverBuoyancyField(s.Group, "m_scriptHoverRepel");
        Line(
            sb,
            "state hover " + (hoverActive ? "true" : "false")
            + " " + MoveHoverBuoyancyBits(hoverHeight)
            + " " + ((int)hoverType).ToString(CultureInfo.InvariantCulture)
            + " " + MoveHoverBuoyancyBits(hoverTau)
            + " " + (hoverRepel ? "true" : "false"));

        Line(sb, "state buoyancy " + MoveHoverBuoyancyBits(s.Part.Buoyancy));
    }

    /// <summary>One of the group's private remembered fields, by name.</summary>
    private static object MoveHoverBuoyancyField(SceneObjectGroup group, string name)
    {
        FieldInfo field = typeof(SceneObjectGroup).GetField(name, BindingFlags.NonPublic | BindingFlags.Instance);
        Require(field is not null, "the group holds no field " + name);
        return field!.GetValue(group);
    }

    /// <summary>A float as eight lowercase hex digits — its bits, exactly.</summary>
    private static string MoveHoverBuoyancyBits(float f)
    {
        return BitConverter.SingleToUInt32Bits(f).ToString("x8", CultureInfo.InvariantCulture);
    }
}