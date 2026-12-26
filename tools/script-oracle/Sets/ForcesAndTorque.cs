// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// forces-and-torque.txt: Q464's (P4.G8.1) recording — the seven script calls
// that store, read and push a force or a torque, at the pin 7dbaf74dd6. The
// LSL bodies are Phlox.ScriptEngine/LSLSystemAPI.cs 2266-2283 (llSetForce),
// 2289-2293 (llGetForce), 2295-2307 (llSetTorque), 2309-2313
// (llSetForceAndTorque), 2320-2334 (llApplyImpulse), 2336-2345
// (llApplyRotationalImpulse) and 2142 (llGetTorque); the stores and the
// forwards they reach are SceneObjectPart.cs 1760-1781 (Force), 1783-1804
// (Torque), 3809-3818 (SetForce), 3823-3832 (SetTorque), 2229-2238
// (ApplyImpulse) and 2298-2307 (ApplyAngularImpulse); the group's own half is
// SceneObjectGroup.cs 3626-3641 (applyImpulse), 3644-3655
// (ApplyAngularImpulse) and 3657-3660 (GetTorque); and the actor members are
// PhysicsActor.cs 398 (Force), 529 (Torque), 570 (AddForce), 599
// (SetScriptForce), 606 (SetScriptTorque) and 609 (AddAngularForce).
//
// Three sections, each its own harness, all three running one script text —
// the Inputs entry below names it once — so the sections differ only in the
// part the script runs on and in what that part's root holds, and all three
// `script` lines carry the same hash.
//
// - physical: the root carries the PrimFlags.Physics bit, set before the part
//   is admitted, and the recording's `actor` line says what that buys:
//   `BasicPhysicsPrim`. The harness answers an actor for a part that is already
//   physical when it arrives and none for one that is not, so
//   Sets/Inertia.cs 7-8's "never holds a physics actor" is true of its own
//   ordering and not of the harness — Inertia (229-235) and Scale (225-231) add
//   the bit after `AddNewSceneObject`, and Inertia's own comment at 231-234 says
//   the scene "never sees a physical part here", while this set's
//   `made.AddFlag` before its `AddNewSceneObject`, as
//   Sets/MoveHoverBuoyancy.cs 342-344 does, adds it before. The section replaces
//   whatever the root holds with a ForcesAndTorqueRecorder over the pin's own
//   NullPhysicsActor (PhysicsActor.cs 661-864, whose Force and Torque at 727
//   and 757 and whose no-op AddForce and AddAngularForce at 830-831 it widens),
//   the shape SceneObjectHoverRepelTests.cs 24-38's Recorder rides and injects
//   at 45, and Sets/MoveHoverBuoyancy.cs 168-242 widened — and every write the
//   root actor takes lands in an ordered log with its value. The log is the four
//   forwards and the two stores behind them: `SetScriptForce` and
//   `SetScriptTorque`
//   (SceneObjectPart.cs 3817 and 3831, each carrying the call's own local flag
//   and the region-axes vector), and `AddForce` and `AddAngularForce`
//   (SceneObjectGroup.cs 3639 and 3652, both passing `false` for the push
//   flag whatever the script asked, because the flag turns the vector at
//   LSLSystemAPI.cs 2279 and 2303 and is not the push flag). The `Force` and
//   `Torque` property setters are overridden too and log like the rest, so an
//   absent `Force` or `Torque` line is the witness that the call reached the
//   actor through SetScriptForce and not through the property — which is the
//   base's own default route, PhysicsActor.cs 599 and 606 both being
//   `{ Force = force; }` and `{ Torque = torque; }`.
//
//   What the script walks is the whole guard, store and cap surface: a read
//   before anything is stored, a force, a local force, a zero force that ends
//   it, a torque, a local torque that zeroes it, the pair in one call, and the
//   four pushes — a plain one, a local one, one over the cap
//   (LSLSystemAPI.cs 2329-2330 turns 30000 along X into 20000 along X, and the
//   log carries the capped vector and not the asked one), and a NaN made at run
//   time by llSqrt(-1.0) because the compiler refuses the infinity literals
//   (TB309, as expr.txt records). The NaN impulse is dropped before it reaches
//   the actor by the LSL guard at 2328 and writes nothing, which is the only
//   witness that guard ran; the NaN rotational impulse has no such test and
//   does reach the actor, so its line carries the NaN's own bits.
//
//   The seven read-backs are the script's own exact text — a comparison's
//   `(string)`, which the pin answers as `1` or `0` (ossl-aes.txt's
//   `distinct 1`) — so each says whether llGetForce or llGetTorque answered
//   the literal it was asked about at that point in the run, and the answer is
//   a byte the Ferroan replay has to match rather than a float the recording
//   has to render.
//
// - nonphys: the part carries the Phantom bit instead, which is the
//   framework's own actor-null path — ApplyPhysics's condition
//   (SceneObjectPart.cs 2356) refuses a phantom that is not physical and the
//   else branch nulls the actor (2365). Here the two guard families answer
//   differently and the recording says both: the four guarded writes return on
//   the flag guard (2276, 2300, 2325, 2341) or on the group's `pa is not null`
//   (3636, 3647) and store nothing — llSetForceAndTorque (2309-2313) carries no
//   guard of its own and returns through the two it calls — while the two reads
//   carry **no** guard at all — llGetForce (2291) and llGetTorque (2142) answer
//   the root's stored pair whatever the part is — and the stored pair is zero,
//   which the seven read-backs split rather than all answer the same: the two
//   that compare against zero still say `1`, and the five that compare against a
//   stored vector say `0`, nothing having been stored to answer them (the third
//   is `72332030` here against the physical section's `72332031`). The section
//   is the witness for "a prim that is not physical".
//
// - linkset: a root and a child, the script in the child and the Physics bit
//   and the recorder on the root, as Sets/Inertia.cs 245-267's linkset section
//   builds one. The root's `actor` line reads `BasicPhysicsPrim` although its
//   bit is set after `SceneHelpers.AddSceneObject` in the linkset branch below,
//   so that path answers an actor whatever the flag's timing, and the recorder
//   replaces it before the rez. The pin's `m_host?.ParentGroup` is the linked
//   group, so the child's writes land on the root's stored pair and the root's
//   actor (SceneObjectPart.cs 3811-3815 and 3825-3829, the two SetForce and
//   SetTorque forwards — not 1772-1776, which is the `Force` property's own
//   route and which this script never takes), and the child's own reads
//   answer the root's (1764-1767 and 1787-1790). The recording reads the root's
//   stored pair through its public getters and the child's own private `m_force`
//   and `m_torque` by reflection — the technique Sets/MoveHoverBuoyancy.cs
//   431-437 uses on a group's private fields, here on the part's — and the two
//   differ: the root holds the pair and the child holds zero, which is the
//   witness for "a child prim".
//
// Every float in this file is hex bits, eight lowercase digits, as the
// move-hover-buoyancy run's writer does (Program.cs 706-712): the compare on
// the Rust side is exact and never rides a decimal round trip. The NaN torque
// is the sign-set NaN the hardware sqrt answers, 0xffc00000 on x86-64
// (ExprBits.cs 33-35), so the recording's second line is `platform` and the
// tool guards this file on any host whose answer differs (`PlatformRecorded`,
// the ExprBits and MoveHoverBuoyancy precedent).
//
// Not recorded here: the attachment branches of the seven calls. llSetForce
// (2271-2275) reaches `World.GetScenePresence` and llApplyImpulse's own route
// (SceneObjectGroup.cs 3628-3632) reaches `m_scene.GetScenePresence`, each for
// a ScenePresence the avatar stack this tool has never stood up — the same
// omission Sets/MoveHoverBuoyancy.cs 88-90 records of its six —
// and so the wearer's local flag, the one Q464's third gap is about, has no
// input here; docs/found/Q464.md 4.1 and 6 carry it, and Q571a owes the
// presence. The turn of a local force under a non-identity rotation is not
// recorded either: the part is at the identity, so 2279 and 2303 multiply by
// it and the log witnesses the flag and not the turning, which rides the
// OpenMetaverse rotation the rot-first-bits sets had to guard (Q338) and which
// the frame tests carry. The `IsDeleted` guards (2270, 2299, 2324, 2340) are
// not recorded because no set deletes a group mid-run, and the archive's
// dropping of the pair (docs/found/Q464.md 4.6) is a persistence fact no
// recording of a live run can carry.
//
// The Rust compare is crates/ferroan-scene/src/frame/tests/
// forces_and_torque_replay.rs: it replays each section through the region-start
// path on a frame whose worker runs, and compares every said line, the ordered
// write log against the frame's forwarded records, and the stored pairs against
// the frame's own script-force state.

using OpenSim.Region.PhysicsModules.SharedBase;

namespace Ferroan.ScriptOracle;

internal static partial class Program
{
    private sealed class ForcesAndTorqueSet : RecordingSet
    {
        public override string Name => "forces-and-torque";

        public override string Record(string revision, bool yengine) =>
            RunForcesAndTorque(revision, yengine);

        // The recording carries the sqrt-made NaN's bits on the angular impulse
        // line — llApplyRotationalImpulse has no finite test, so the NaN reaches
        // the actor — and the hardware sqrt's NaN sign is the platform's and the
        // .NET build's (ExprBits.cs 22-24), so the second line names the platform
        // and the tool guards the file on any other host.
        public override bool PlatformRecorded => true;

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("forces-and-torque.lsl", ForcesAndTorqueScript),
            };
    }

    // ── The section's facts ───────────────────────────────────────────────────

    /// <summary>
    /// Where the group starts: the same round, binary-exact point inside the
    /// test region every other scene set uses, so no call in the script reads
    /// a position the region has to move first.
    /// </summary>
    private static readonly Vector3 ForcesAndTorqueAt = new(100f, 100f, 20f);

    /// <summary>
    /// The extra pump window after the run settles, as the move-hover-buoyancy
    /// run's: a line that comes late is recorded, and an overshoot fails the
    /// count.
    /// </summary>
    private static readonly TimeSpan ForcesAndTorqueExtraWindow = TimeSpan.FromMilliseconds(500);

    /// <summary>
    /// One section's live pieces: the harness, the group, the part the script
    /// runs in, that part's group root, what the root's actor held before the
    /// section replaced it, the recorder (null where the section injects none),
    /// the rezzed script's item and its event tap.
    /// </summary>
    private sealed record ForcesAndTorqueSection(
        SchedulerHarness H,
        SceneObjectGroup Group,
        SceneObjectPart Part,
        SceneObjectPart Root,
        string ActorBefore,
        ForcesAndTorqueRecorder Recorder,
        UUID Item,
        EventTap Tap) : IDisposable
    {
        public void Dispose() => H.Dispose();
    }

    /// <summary>
    /// A stand-in root actor over the pin's own NullPhysicsActor, recording every
    /// force, torque and push the script's calls reach in the order they reach
    /// it, with its value. The base absorbs what this does not override; the
    /// seven calls' path touches only these.
    /// </summary>
    private sealed class ForcesAndTorqueRecorder : NullPhysicsActor
    {
        public readonly List<string> Calls = new();

        private Vector3 m_force;
        private Vector3 m_torque;

        public override Vector3 Force
        {
            get => m_force;
            set
            {
                m_force = value;
                Calls.Add("Force " + ForcesAndTorqueVector(value));
            }
        }

        public override Vector3 Torque
        {
            get => m_torque;
            set
            {
                m_torque = value;
                Calls.Add("Torque " + ForcesAndTorqueVector(value));
            }
        }

        public override void SetScriptForce(Vector3 force, bool local) =>
            Calls.Add(
                "SetScriptForce "
                + ForcesAndTorqueVector(force)
                + " "
                + (local ? "true" : "false"));

        public override void SetScriptTorque(Vector3 torque, bool local) =>
            Calls.Add(
                "SetScriptTorque "
                + ForcesAndTorqueVector(torque)
                + " "
                + (local ? "true" : "false"));

        public override void AddForce(Vector3 force, bool pushforce) =>
            Calls.Add(
                "AddForce "
                + ForcesAndTorqueVector(force)
                + " "
                + (pushforce ? "true" : "false"));

        public override void AddAngularForce(Vector3 force, bool pushforce) =>
            Calls.Add(
                "AddAngularForce "
                + ForcesAndTorqueVector(force)
                + " "
                + (pushforce ? "true" : "false"));
    }

    /// <summary>
    /// The one script all three sections run: nineteen says in the order the
    /// file header walks, each answered by a marker so the recording carries
    /// every call's return, and each read answered by the comparison's own
    /// `(string)` so the recording carries what llGetForce and llGetTorque
    /// answered and not merely that they returned. The NaN is made at run time
    /// (llSqrt(-1.0)) because the compiler refuses the infinity literals
    /// (TB309), and every zero float literal is +0.0 so the constant pool's sign
    /// dedup (TB310) has nothing to fold.
    /// </summary>
    private const string ForcesAndTorqueScript =
        "default\n{\n    state_entry()\n    {\n"
        + "        llSay(0, \"r1 \" + (string)(llGetForce() == <0.0,0.0,0.0>));\n"
        + "        llSay(0, \"r2 \" + (string)(llGetTorque() == <0.0,0.0,0.0>));\n"
        + "        llSetForce(<10.0,0.0,0.0>, 0);\n        llSay(0, \"f1\");\n"
        + "        llSay(0, \"r3 \" + (string)(llGetForce() == <10.0,0.0,0.0>));\n"
        + "        llSetForce(<0.0,-2.5,0.0>, 1);\n        llSay(0, \"f2\");\n"
        + "        llSay(0, \"r4 \" + (string)(llGetForce() == <0.0,-2.5,0.0>));\n"
        + "        llSetForce(<0.0,0.0,0.0>, 0);\n        llSay(0, \"f3\");\n"
        + "        llSetTorque(<0.0,0.0,3.25>, 0);\n        llSay(0, \"t1\");\n"
        + "        llSay(0, \"r5 \" + (string)(llGetTorque() == <0.0,0.0,3.25>));\n"
        + "        llSetTorque(<0.0,0.0,0.0>, 1);\n        llSay(0, \"t2\");\n"
        + "        llSetForceAndTorque(<1.0,2.0,3.0>, <0.5,-0.5,0.25>, 0);\n        llSay(0, \"p1\");\n"
        + "        llSay(0, \"r6 \" + (string)(llGetForce() == <1.0,2.0,3.0>));\n"
        + "        llSay(0, \"r7 \" + (string)(llGetTorque() == <0.5,-0.5,0.25>));\n"
        + "        llApplyImpulse(<5.0,0.0,0.0>, 0);\n        llSay(0, \"i1\");\n"
        + "        llApplyImpulse(<0.0,0.0,7.5>, 1);\n        llSay(0, \"i2\");\n"
        + "        llApplyImpulse(<30000.0,0.0,0.0>, 0);\n        llSay(0, \"i3\");\n"
        + "        llApplyImpulse(<llSqrt(-1.0),0.0,0.0>, 0);\n        llSay(0, \"i4\");\n"
        + "        llApplyRotationalImpulse(<0.0,0.0,1.0>, 0);\n        llSay(0, \"a1\");\n"
        + "        llApplyRotationalImpulse(<llSqrt(-1.0),0.0,0.0>, 0);\n        llSay(0, \"a2\");\n"
        + "    }\n}\n";

    // ── The run ───────────────────────────────────────────────────────────────

    private static string RunForcesAndTorque(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);
        Line(sb, "platform " + HostPlatform());

        // ── physical: the store, the two forwards and the cap on a recording actor ──
        using (var s = MakeForcesAndTorqueSection(yengine, ForcesAndTorqueShape.Physical))
        {
            Line(sb, "section physical");
            Line(sb, "engine " + s.H.Engine.Name);
            Line(sb, "actor " + s.ActorBefore);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ForcesAndTorqueScript))));
            PumpForcesAndTorqueTo(s, 19);
            WriteForcesAndTorqueSlice(sb, s);
            Require(s.Recorder is not null, "the physical section holds no recorder");
            foreach (string write in s.Recorder.Calls)
            {
                Line(sb, "write " + write);
            }
            WriteForcesAndTorqueState(sb, s);
            Line(sb, "queue " + s.Tap.Queue().Count);
        }

        // ── nonphys: the flag guards, and the two reads that carry none ──
        using (var s = MakeForcesAndTorqueSection(yengine, ForcesAndTorqueShape.NonPhysical))
        {
            Line(sb, "section nonphys");
            Line(sb, "engine " + s.H.Engine.Name);
            Line(sb, "actor " + s.ActorBefore);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ForcesAndTorqueScript))));
            Require(s.Part.PhysActor is null, "the nonphys part holds an actor");
            PumpForcesAndTorqueTo(s, 19);
            WriteForcesAndTorqueSlice(sb, s);
            Require(s.Recorder is null, "the nonphys section holds a recorder");
            WriteForcesAndTorqueState(sb, s);
            Line(sb, "queue " + s.Tap.Queue().Count);
        }

        // ── linkset: the child's calls land on the root's store and its actor ──
        using (var s = MakeForcesAndTorqueSection(yengine, ForcesAndTorqueShape.Linkset))
        {
            Line(sb, "section linkset");
            Line(sb, "engine " + s.H.Engine.Name);
            Line(sb, "actor " + s.ActorBefore);
            Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(ForcesAndTorqueScript))));
            Require(
                !ReferenceEquals(s.Part, s.Root),
                "the linkset section holds no child part distinct from its root");
            PumpForcesAndTorqueTo(s, 19);
            WriteForcesAndTorqueSlice(sb, s);
            Require(s.Recorder is not null, "the linkset section holds no recorder");
            foreach (string write in s.Recorder.Calls)
            {
                Line(sb, "write " + write);
            }
            WriteForcesAndTorqueState(sb, s);
            Line(sb, "queue " + s.Tap.Queue().Count);
        }

        return sb.ToString();
    }

    /// <summary>Which of the three sections a harness is built for.</summary>
    private enum ForcesAndTorqueShape
    {
        /// <summary>A single root part carrying the Physics bit.</summary>
        Physical,

        /// <summary>A single part carrying the Phantom bit and no actor.</summary>
        NonPhysical,

        /// <summary>A physical root and a child, the script in the child.</summary>
        Linkset,
    }

    /// <summary>
    /// A section's harness and part: the chat config and the ChatModule that
    /// records every llSay, the id counter pinned before anything below is
    /// created (Sets/Damage.cs 118-122's precedent — the pin seeds it from
    /// Random.Shared, Scene.cs 870, over the field's declared 720000 at
    /// SceneBase.cs 104), the part flagged Physics or Phantom before the rez so
    /// the framework's ApplyPhysics (2335) answers an actor for the first and
    /// nulls it for the second, the root at its start position and the identity,
    /// the recorder over whatever the part held, and the script's own item —
    /// RezScriptInto draws a fresh asset and item id, so no two sections share a
    /// bytecode key. The linkset section builds Sets/Inertia.cs 245-267's root and
    /// child, flags the root and rezzes into the child.
    /// </summary>
    private static ForcesAndTorqueSection MakeForcesAndTorqueSection(
        bool yengine,
        ForcesAndTorqueShape shape)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        typeof(SceneBase)
            .GetField("m_lastAllocatedLocalId", BindingFlags.NonPublic | BindingFlags.Instance)!
            .SetValue(h.Scene, 720000);

        SceneObjectPart part;
        SceneObjectPart root;
        SceneObjectGroup group;
        if (shape == ForcesAndTorqueShape.Linkset)
        {
            // AddSceneObject answers a group, and LinkToGroup is the group's
            // (SceneObjectGroup.cs 4257), so both halves are linked as groups
            // and the child is the linked group's root part — Sets/Inertia.cs
            // 248-251's shape exactly.
            var rootGroup = SceneHelpers.AddSceneObject(h.Scene, "ForcesAndTorqueRoot", Owner);
            var childGroup = SceneHelpers.AddSceneObject(h.Scene, "ForcesAndTorqueChild", Owner);
            var child = childGroup.RootPart;
            rootGroup.RootPart.AddFlag(PrimFlags.Physics);
            rootGroup.LinkToGroup(childGroup);
            // OnRezScript resolves the script's host through this very lookup
            // (PhloxEngine.cs), as Sets/Inertia.cs 252-257 requires.
            Require(
                h.Scene.GetSceneObjectPart(child.LocalId) != null,
                "the scene does not resolve the child part after linking");
            rootGroup.AbsolutePosition = ForcesAndTorqueAt;
            root = rootGroup.RootPart;
            part = child;
            group = rootGroup;
        }
        else
        {
            var made = new SceneObjectPart(
                    Owner,
                    PrimitiveBaseShape.Default,
                    Vector3.Zero,
                    Quaternion.Identity,
                    Vector3.Zero)
            {
                Name = PrimName,
                UUID = Source,
                Scale = Vector3.One,
            };
            made.AddFlag(shape == ForcesAndTorqueShape.Physical ? PrimFlags.Physics : PrimFlags.Phantom);
            var madeGroup = new SceneObjectGroup(made);
            h.Scene.AddNewSceneObject(madeGroup, false);
            // The part and not the group: the group's setter starts a crossing
            // and returns without setting outside the region (SceneObjectGroup.cs
            // 938-955); no call below reads the position, and the part is where
            // the actor lives.
            made.GroupPosition = ForcesAndTorqueAt;
            root = made;
            part = made;
            group = madeGroup;
        }

        string actorBefore = root.PhysActor is null ? "none" : root.PhysActor.GetType().Name;
        ForcesAndTorqueRecorder recorder = null;
        if (shape != ForcesAndTorqueShape.NonPhysical)
        {
            recorder = new ForcesAndTorqueRecorder();
            root.PhysActor = recorder;
        }

        UUID item = h.RezScriptInto(part, ForcesAndTorqueScript);
        var tap = new EventTap(h, item);
        return new ForcesAndTorqueSection(h, group, part, root, actorBefore, recorder, item, tap);
    }

    /// <summary>
    /// Pumps until the run said every marker and settled, then a fixed window,
    /// then the exact count: an undershoot stops at the cap, and an overshoot —
    /// an event the design does not expect — fails here naming the count it
    /// found.
    /// </summary>
    private static void PumpForcesAndTorqueTo(ForcesAndTorqueSection s, int want)
    {
        var h = s.H;
        if (!s.Tap.PumpUntil(() => h.SaidOn.Count >= want && h.RunStateOf(s.Item) == "Waiting", Cap))
            throw new InvalidOperationException(
                $"the forces-and-torque script did not settle at {want} says: " + h.Diagnose(s.Item));
        s.Tap.PumpFor(ForcesAndTorqueExtraWindow);
        if (h.RunStateOf(s.Item) != "Waiting")
            throw new InvalidOperationException("the forces-and-torque script is " + h.RunStateOf(s.Item));
        if (h.SaidOn.Count != want)
            throw new InvalidOperationException(
                $"the forces-and-torque run said {h.SaidOn.Count} lines at a phase that expects {want}");
    }

    /// <summary>
    /// The said lines, each one on channel 0, as hex — the writer
    /// <see cref="AppendSaidCases"/> uses, so the recording's markers are the
    /// same bytes the float sets' cases are.
    /// </summary>
    private static void WriteForcesAndTorqueSlice(StringBuilder sb, ForcesAndTorqueSection s)
    {
        foreach (var (channel, message) in s.H.SaidOn)
        {
            if (channel != 0)
                throw new InvalidOperationException("the forces-and-torque script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
    }

    /// <summary>
    /// The section's stored state after its run. `state force` and `state
    /// torque` are the group root's stored pair through its public getters
    /// (SceneObjectPart.cs 1760-1781 and 1783-1804), which is what llGetForce
    /// and llGetTorque answer; `state force-stored` and `state torque-stored`
    /// are the part the script ran in's own private `m_force` and `m_torque`,
    /// read by reflection, and on the two single-part sections the same field
    /// the root's getter answers while on the linkset section they are the
    /// child's, which stays at zero. Every float as hex bits.
    /// </summary>
    private static void WriteForcesAndTorqueState(StringBuilder sb, ForcesAndTorqueSection s)
    {
        Line(sb, "state force " + ForcesAndTorqueVector(s.Root.Force));
        Line(sb, "state torque " + ForcesAndTorqueVector(s.Root.Torque));
        Line(sb, "state force-stored " + ForcesAndTorqueVector(ForcesAndTorqueStored(s.Part, "m_force")));
        Line(sb, "state torque-stored " + ForcesAndTorqueVector(ForcesAndTorqueStored(s.Part, "m_torque")));
    }

    /// <summary>One of the part's private stored vectors, by name.</summary>
    private static Vector3 ForcesAndTorqueStored(SceneObjectPart part, string name)
    {
        FieldInfo field = typeof(SceneObjectPart).GetField(name, BindingFlags.NonPublic | BindingFlags.Instance);
        Require(field is not null, "the part holds no field " + name);
        return (Vector3)field!.GetValue(part)!;
    }

    /// <summary>A Vector3 as three floats of eight lowercase hex digits each.</summary>
    private static string ForcesAndTorqueVector(Vector3 v) =>
        ForcesAndTorqueBits(v.X) + " " + ForcesAndTorqueBits(v.Y) + " " + ForcesAndTorqueBits(v.Z);

    /// <summary>A float as eight lowercase hex digits — its bits, exactly.</summary>
    private static string ForcesAndTorqueBits(float f) =>
        BitConverter.SingleToUInt32Bits(f).ToString("x8", CultureInfo.InvariantCulture);
}
