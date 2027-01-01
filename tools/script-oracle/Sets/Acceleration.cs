// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// acceleration.txt: Q934's (P4.G8.2b) `llGetAccel`, the tenth name of the
// velocity and mass family and the one whose value no body keeps. Five sections
// and six runs over **one** script, `acceleration-read.lsl`, which says a single
// line — `"accel " + V(llGetAccel())` — so a section's answer differs from
// another's only where the rig differs and never where the question differs.
//
// The read is `llGetAccel()` (LSLSystemAPI.cs 2128-2133 at Pin10
// 7dbaf74dd6): `m_host?.ParentGroup`, and a null group, an attachment or a part
// that is not its group's root all answer `Vector3.Zero` (2130-2131), the two
// gates the SL wiki line above the method names. Otherwise it answers
// `m_host.Acceleration` (SceneObjectPart.cs 1123-1149), whose getter refreshes
// its `m_acceleration` cache from `actor.Acceleration` **only while
// `actor != null && actor.IsPhysical`** (1128-1132) and answers the cache
// otherwise (1133). The cache is `protected Vector3 m_acceleration` at 382 with
// no initialiser, so a part built in memory starts at zero — but a restored one
// does not: all three backends assign the persisted `AccelerationX/Y/Z` column
// through the property's own setter (`MySQLSimulationData.cs` 1120-1124,
// `PGSQLSimulationData.cs` 1339-1342, `SQLiteSimulationData.cs` 1789-1793), and
// the setter writes the cache on every one of them (1136-1148). Every section
// this set records is built in memory and carries no column, which is why the
// `nonphysical` section answers zero on both sides for that reason and not
// because the pin drops the column.
//
// The five sections are the getter's two arms and the guard's two gates, one
// section each, and the pin states four of the five of its own in
// `PhysicsStatusAndReadoutTests.cs` 264-293 off a `NullPhysicsActor` stand-in
// carrying `Accel`:
//
// - rest: a part with no Physics flag, whose actor does not answer `IsPhysical` —
//   the `actor != null && actor.IsPhysical` arm of 1129 failing, which answers the
//   cache the field was created with however the arm fails. The harness's scene
//   does hold a physics module: `SceneHelpers`' constructor starts a `BasicScene`
//   (SceneHelpers.cs 100, 331-343) and `SetupScene` adds it to the test scene
//   (165-166), so the admission at `SceneObjectPart.cs` 4988-4992 — the only door
//   to an actor a part has — installs a `BasicPhysicsPrim`, whose `IsPhysical` is
//   hard-coded false with a swallowing setter (BasicPhysicsPrim.cs 85-89) and so
//   cannot answer the other way. The section states the actor as it finds it on an
//   `actor` line rather than assuming that type, and requires the property the
//   section turns on. This is `velocity-mass.txt`'s `rest` section read through
//   the one name that reaches it.
//
// - body: `PrimFlags.Physics` and a stand-in answering `IsPhysical` true and
//   carrying `Accel = (1, 2, -3)`, the literal `GetAccelReturnsThePhysicalObjects
//   Acceleration` (266-273, whose `Accel` is at 270) gives its `Body`. This is
//   the one section where the read reaches an actor, and both vectors anywhere in
//   this file are the pin's own: this one, and the `(0, 0, 5)` of
//   `GetAccelInAnAttachmentIsZero` (285-293, at 290 and 291) that the `child`
//   and `attachment` sections give. Three lines state the rig beside the run —
//   `physical 1`, `actor-accel 1 2 -3` and `host-accel 1 2 -3` — the last being
//   what the part's own getter answers, which is the figure the run says.
//
// - nonphysical: the same part, the same flag and the same `(1, 2, -3)`, with
//   the stand-in's `IsPhysical` false. Three lines state the rig beside the run —
//   `physical 0`, `actor-accel 1 2 -3` and `host-accel 0 0 0` — because the
//   answer alone would not tell the reader which arm refused: the actor holds a
//   value, the getter declines to take it, and the part answers the cache's zero
//   and not the actor's. `body` carries the same three lines with the bit turned
//   the other way, so the pair says the bit is what decides and not the flag or
//   the stand-in's content.
//   `NullPhysicsActor.IsPhysical` (PhysicsActor.cs 783-787) is false and swallows
//   its own write, so this stand-in has to be told at construction rather than
//   turned afterwards, and the section builds one that is born not physical
//   instead of flipping the bit between two runs the way the pin's native
//   `A_non_physical_prim_has_no_acceleration` (PrimAccelerationTests.cs 61-77)
//   does on a Jolt body. The two are not the same read: that one asks the
//   **actor**, whose `JoltPrim.Acceleration` is `_isPhysical ? _acceleration :
//   Vector3.Zero` (JoltPrim.cs 1989-1991) and so answers zero, while `llGetAccel`
//   asks the **part**, whose getter answers the cache — the figure the last
//   physical read left there. A section that flipped the bit between runs would
//   therefore record the remembered value and not zero, which is a state no
//   harness test of the pin states and one Ferroan answers from the stored
//   `ObjectPart.acceleration` instead (docs/found/Q465b.md, Q934's entry).
//
// - child: a root and a linked child, the script run from **each** of them, so
//   the section carries the rig's own capability beside the gate. `root` rezzes
//   into the physical root and answers `(1, 2, -3)`; `child` rezzes into the
//   child and answers zero, with `child-accel 0 0 5` and `root-accel 1 2 -3`
//   stated beside it. The two field lines are the witness, and they are the
//   reason the child holds a stand-in at all: the pin's own
//   `GetAccelInAChildIsZero` (275-283) links a child and gives it no actor, so
//   there the child's own `Acceleration` is the cache's zero and dropping the
//   `group.RootPart != m_host` gate at 2131 would leave the answer at zero
//   either way. Giving the child the `(0, 0, 5)` of the attachment test makes
//   the gate load-bearing here, and `child-accel` records what it refuses.
//
// - attachment: a group worn on a presence by the three writes
//   `AttachmentsModule.cs` 1144-1152 runs, its root holding the physical
//   stand-in the pin's own attachment test gives it and carrying `(0, 0, 5)`.
//   `host-accel 0 0 5` states what the gate refuses, and the run answers zero.
//   Unlike `child`, this section needs no second run to be load-bearing: the
//   stand-in keeps answering `IsPhysical` true while the group is worn, so
//   dropping `group.IsAttachment` at 2131 would answer `(0, 0, 5)` here and not
//   zero. The wearer holds no stand-in of its own, which the pin's test does
//   (290) and which reaches no line: `llGetAccel` has **no** wearer branch,
//   unlike `llGetVel` (2119-2120) and `llGetMass` (2376-2377), both of which
//   Q465a recorded for that reason.
//
// The runs rezz into the placed part (the harness's `RezScriptInto`), as the
// velocity-mass set's runs do, and the answers are the engine's and the part's.
// The physics module the harness's scene holds is the basic one and not Jolt, and
// the only actors the read reaches in it are that module's own `BasicPhysicsPrim`
// and the stand-ins this file builds, so no section here can name a Jolt figure;
// `crates/ferroan-scene/src/frame/tests/acceleration_worker.rs` is the
// only place one exists, and it takes its band from the pin's native
// `A_falling_prim_accelerates_down_and_a_resting_one_does_not`
// (PrimAccelerationTests.cs 29-59) and not from this file.

namespace Ferroan.ScriptOracle;

// The stand-in's base. `GlobalUsings.cs` carries every using the oracle's files
// share and this one is not among them, so the set names it itself.
using OpenSim.Region.PhysicsModules.SharedBase;

internal static partial class Program
{
    private sealed class AccelerationSet : RecordingSet
    {
        public override string Name => "acceleration";

        public override string Record(string revision, bool yengine) =>
            RunAcceleration(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[] { ("acceleration-read.lsl", AccelerationReadScript) };
    }

    // ── The keys the sections name ────────────────────────────────────────────

    /// The root part's key, the binding's own id: `llGetAccel` is 46501 of the
    /// 46500-46509 block Q465 took nine ids from, the one it left free for this
    /// row (docs/found/Q465.md 3 and 24), and no other set claims it.
    private const string AccelerationRootKey = "00000000-0000-0000-0000-000000046501";

    /// The child's key, a key of the same shape no other set claims. Only the
    /// `child` section gives it to a part.
    private const string AccelerationChildKey = "00000000-0000-0000-0000-000000046502";

    /// The wearer's key: the key the harness makes a presence of and the key the
    /// worn group's <c>AttachedAvatar</c> names. Only the `attachment` section
    /// wears anything.
    private const string AccelerationWearerKey = "00000000-0000-0000-0000-000000046503";

    // ── The two vectors the pin's own tests state ─────────────────────────────

    /// <c>GetAccelReturnsThePhysicalObjectsAcceleration</c>'s and
    /// <c>GetAccelInAChildIsZero</c>'s <c>Body.Accel</c>
    /// (PhysicsStatusAndReadoutTests.cs 270 and 279): the figure a physical
    /// stand-in carries in the `body`, `nonphysical` and `child` sections, and
    /// the one number the pin states for this read.
    private static readonly Vector3 AccelerationBodyAccel = new(1f, 2f, -3f);

    /// <c>GetAccelInAnAttachmentIsZero</c>'s <c>Body.Accel</c> (292), also given
    /// the pin's attachment-test wearer at 291: the figure the `child` section's
    /// child and the `attachment` section's root carry, so that each gate has a
    /// value to refuse and the zero it answers is the gate's and not the rig's.
    private static readonly Vector3 AccelerationRefusedAccel = new(0f, 0f, 5f);

    // ── The script ────────────────────────────────────────────────────────────

    // The one question of the set, as the array the oracle's said-case builder
    // takes. A single tuple is not one, and the builder's parameter is an array
    // because the sets that ask several questions pass several.
    private static readonly (string Name, string Expr)[] AccelerationCases =
    {
        // llGetAccel: the whole vector, the one read the pin's three gates stand
        // in front of (LSLSystemAPI.cs 2128-2133). No component is asked alone, so
        // a section's answer differs from another's only where its rig differs.
        ("accel", "V(llGetAccel())"),
    };

    /// The one script all six runs share, through the oracle's own said-case
    /// builder: the exact-text prelude, then a single line. One question in five
    /// sections means a section's answer differs from another's only where its
    /// rig differs, and the six said lines are six readings of one string.
    private static string AccelerationReadScript =>
        ExactScript(AccelerationCases);

    // ── The stand-in ──────────────────────────────────────────────────────────

    /// <summary>
    /// The row's stand-in: a <see cref="NullPhysicsActor"/> that answers
    /// <c>IsPhysical</c> as it was told to and stores the acceleration the part's
    /// getter reads from it. Everything else is left alone — <c>Mass</c> stays
    /// its <c>0f</c>, <c>Position</c> its <c>Vector3.Zero</c> and
    /// <c>Orientation</c> the identity (PhysicsActor.cs 771-787) — because no
    /// line this set records reads any of them, and because
    /// <c>SceneObjectPart.Acceleration</c>'s setter writes
    /// <c>actor.Acceleration</c> only while the actor is physical and the part is
    /// its group's root (1143-1147), a write no script here makes and one this
    /// stand-in swallows exactly as the pin's own <c>Body</c> does (82).
    /// </summary>
    private sealed class AccelerationActor : NullPhysicsActor
    {
        private readonly bool m_physical;
        private readonly Vector3 m_accel;

        public AccelerationActor(bool physical, Vector3 accel)
        {
            m_physical = physical;
            m_accel = accel;
        }

        public override bool IsPhysical
        {
            get { return m_physical; }
            set { }
        }

        public override Vector3 Acceleration
        {
            get { return m_accel; }
            set { }
        }
    }

    // ── The run ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The five sections, each in a harness of its own so no section's part,
    /// flag, wearer or stand-in reaches the next.
    /// </summary>
    private static string RunAcceleration(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── rest: the part whose actor does not answer IsPhysical ──
        using (var h = AccelerationHarness(yengine))
        {
            var part = AccelerationPart("AccelRest", AccelerationRootKey);
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            // What this section turns on is the getter's `actor != null &&
            // actor.IsPhysical` arm (SceneObjectPart.cs 1128-1132) failing, and not
            // any particular way of failing it. The harness's scene does hold a
            // physics module — `SceneHelpers`' constructor starts a `BasicScene`
            // (SceneHelpers.cs 100, 331-343) and `SetupScene` adds it (165-166) — so
            // the admission at SceneObjectPart.cs 4988-4992 installs a
            // `BasicPhysicsPrim`, whose `IsPhysical` is hard-coded false with a
            // swallowing setter (BasicPhysicsPrim.cs 85-89). The field line below
            // states the actor as it is found rather than assuming that type, and
            // the require states the property. An actor that answered IsPhysical
            // here would make this the body section's rig, and the run would record
            // a figure the section does not ask for.
            var actor = part.PhysActor;
            Require(
                actor is null || !actor.IsPhysical,
                "the harness gave the resting part an actor that answers IsPhysical, which is the body section's rig");
            Line(sb, "section rest");
            Line(sb, "engine " + h.Engine.Name);
            RunAccelerationSection(h, sb, part, "read",
                "actor " + (actor is null ? "none" : actor.GetType().Name));
        }

        // ── body: the flag and the stand-in, the read that reaches an actor ──
        using (var h = AccelerationHarness(yengine))
        {
            var part = AccelerationPart("AccelBody", AccelerationRootKey);
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            // The flag after the part is in the scene, as the velocity-mass set's
            // physical section sets it, and the stand-in after the flag: the scene's
            // basic physics module already put a `BasicPhysicsPrim` on the part when
            // it was added above, and the stand-in below replaces it, so the one the
            // run reads is the only actor the part holds at that point.
            part.AddFlag(PrimFlags.Physics);
            part.PhysActor = new AccelerationActor(true, AccelerationBodyAccel);
            Line(sb, "section body");
            Line(sb, "engine " + h.Engine.Name);
            RunAccelerationSection(h, sb, part, "read",
                "physical " + (part.PhysActor.IsPhysical ? 1 : 0),
                "actor-accel " + V(part.PhysActor.Acceleration),
                "host-accel " + V(part.Acceleration));
        }

        // ── nonphysical: the same rig with the actor's bit turned off ──
        using (var h = AccelerationHarness(yengine))
        {
            var part = AccelerationPart("AccelStatic", AccelerationRootKey);
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            part.AddFlag(PrimFlags.Physics);
            // Born not physical rather than turned afterwards, for the reason the
            // file's doc gives: the base class swallows the write (783-787), and
            // a stand-in that could not be turned would leave the two sections
            // differing in nothing the recording can see.
            part.PhysActor = new AccelerationActor(false, AccelerationBodyAccel);
            Line(sb, "section nonphysical");
            Line(sb, "engine " + h.Engine.Name);
            RunAccelerationSection(h, sb, part, "read",
                "physical " + (part.PhysActor.IsPhysical ? 1 : 0),
                "actor-accel " + V(part.PhysActor.Acceleration),
                "host-accel " + V(part.Acceleration));
        }

        // ── child: the same script from the root and from the child ──
        using (var h = AccelerationHarness(yengine))
        {
            var rootPart = AccelerationPart("AccelRoot", AccelerationRootKey);
            var childPart = AccelerationPart("AccelChild", AccelerationChildKey);
            var rootGroup = new SceneObjectGroup(rootPart);
            var childGroup = new SceneObjectGroup(childPart);
            h.Scene.AddNewSceneObject(rootGroup, false);
            h.Scene.AddNewSceneObject(childGroup, false);
            rootGroup.LinkToGroup(childGroup);
            // As the velocity-mass set's linkset section requires: the script's
            // host resolves through this very lookup (PhloxEngine.cs).
            Require(h.Scene.GetSceneObjectPart(childPart.LocalId) != null,
                "the scene does not resolve the child part after linking");
            Require(rootGroup.PrimCount == 2, "the child linkset does not hold two parts");
            rootGroup.AbsolutePosition = PrimAt;
            // The flag on the root alone, as the pin's own child test sets it
            // (275-283), and a stand-in on the child that the pin's test does not
            // give — the reason and the value the file's doc states.
            rootPart.AddFlag(PrimFlags.Physics);
            rootPart.PhysActor = new AccelerationActor(true, AccelerationBodyAccel);
            childPart.PhysActor = new AccelerationActor(true, AccelerationRefusedAccel);
            var root = rootGroup.RootPart;
            var child = childPart;
            // The two facts the `child` run's zero rests on: the script's host
            // names the linked group, and that group's root is the other part. The
            // gate at 2131 is `group.RootPart != m_host`, so a group whose root
            // resolved to the child would let the read through and answer
            // `(0, 0, 5)` where the recording says zero.
            Require(child.ParentGroup == rootGroup,
                "the child part does not name the group it was linked into");
            Require(rootGroup.RootPart == rootPart,
                "the linked group's root is not the part the script also runs from");
            Line(sb, "section child");
            Line(sb, "engine " + h.Engine.Name);
            RunAccelerationSection(h, sb, root, "root");
            RunAccelerationSection(h, sb, child, "child",
                "child-accel " + V(child.Acceleration),
                "root-accel " + V(root.Acceleration));
        }

        // ── attachment: the worn group, the guard's second gate ──
        using (var h = AccelerationHarness(yengine))
        {
            Viewer(h, new UUID(AccelerationWearerKey), PrimAt);
            var wearer = h.Scene.GetScenePresence(new UUID(AccelerationWearerKey));
            Require(wearer != null, "the scene does not resolve the wearer " + AccelerationWearerKey);
            var part = AccelerationPart("AccelWorn", AccelerationRootKey);
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            // The stand-in after the part is placed and before it is worn, with no
            // Physics flag: the pin's own attachment test (285-293) sets neither
            // the flag nor a wearer actor, and the getter tests the **actor's**
            // physical bit and not the part's flag (1129).
            part.PhysActor = new AccelerationActor(true, AccelerationRefusedAccel);
            // The part is its group's root before the wear, so the zero the run
            // answers is the `group.IsAttachment` gate at 2131 and not the child
            // gate beside it. Checked on both sides of the wear for the same
            // reason: `AddAttachment` moves the group, and a root it stopped being
            // would make the section record the other gate.
            Require(group.RootPart == part, "the unworn group's root is not the part the script reads");
            var worn = new UUID(AccelerationWearerKey);
            group.AttachedAvatar = worn;
            group.IsAttachment = true;
            wearer.AddAttachment(group);
            Require(wearer.GetAttachmentsCount() == 1, "the wearer does not hold the attachment");
            Require(group.IsAttachment, "the worn group does not answer as an attachment");
            Require(group.AttachedAvatar == worn, "the worn group does not name its wearer");
            Require(group.RootPart == part, "wearing the group moved its root off the part the script reads");
            Line(sb, "section attachment");
            Line(sb, "engine " + h.Engine.Name);
            RunAccelerationSection(h, sb, part, "worn",
                "worn " + (group.IsAttachment ? 1 : 0),
                "host-accel " + V(part.Acceleration));
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the five sections: the chat throttle's config the said run
    /// uses and the ChatModule that records every llSay, as the velocity-mass
    /// harness is. No module is added here for physics and none for attachments:
    /// the basic physics scene the <c>rest</c> section meets comes from
    /// <c>SceneHelpers</c>' constructor and not from this harness, and the wearer
    /// the last section builds is a presence the harness holds and a group the
    /// presence holds, which is all <c>llGetAccel</c> looks up, and the four
    /// earlier sections need nothing at all beyond the scene.
    /// </summary>
    private static SchedulerHarness AccelerationHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// A section's part: the default shape at the harness's own placement, named
    /// and keyed as the other sets' are, and stood at the identity — no line this
    /// set records carries a rotation, and a stand-in that answers
    /// <c>Orientation</c>'s identity would erase one anyway.
    /// </summary>
    private static SceneObjectPart AccelerationPart(string name, string key) =>
        new(Owner, PrimitiveBaseShape.Default, Vector3.Zero, Quaternion.Identity, Vector3.Zero)
        {
            Name = name,
            UUID = new UUID(key),
        };

    /// <summary>
    /// One section run: rez <see cref="AccelerationReadScript"/> into
    /// <paramref name="part"/>, pump until it settled and waits, and write the
    /// run's lines — its name, its script's hash, the one line it said and the
    /// queue it left — then any field lines the caller asked for, read after the
    /// run. The run fails loudly unless the script settled and said exactly one
    /// line on channel 0, so a section whose gate threw or whose read answered
    /// twice cannot pass as a recording.
    /// </summary>
    private static void RunAccelerationSection(
        SchedulerHarness h, StringBuilder sb, SceneObjectPart part,
        string name, params string[] fields)
    {
        int before = h.SaidOn.Count;
        UUID item = h.RezScriptInto(part, AccelerationReadScript);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the acceleration " + name + " script did not settle: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException(
                "the acceleration " + name + " script is " + h.RunStateOf(item));
        var runSaid = h.SaidOn.Skip(before).ToList();
        if (runSaid.Count != 1)
            throw new InvalidOperationException(
                $"the acceleration {name} run said {runSaid.Count} lines, not 1");
        Line(sb, "run " + name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(AccelerationReadScript))));
        foreach (var (channel, message) in runSaid)
        {
            if (channel != 0)
                throw new InvalidOperationException(
                    "the acceleration " + name + " script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
        foreach (var field in fields)
            Line(sb, field);
    }
}