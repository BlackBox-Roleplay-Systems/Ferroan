// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

// velocity-mass.txt: Q465's nine velocity and mass readouts (P4.G8.2), in four
// sections over four part states:
//
// - rest: an actor-less part with no Physics flag. The harness's scene never
//   holds a physics actor (Inertia.cs's root section records the same), so
//   every read answers the pin's null-actor arm: `SceneObjectPart.Velocity`'s
//   getter refreshes its cache only inside `actor != null && actor.IsPhysical`
//   (`SceneObjectPart.cs` 1046-1058) and `AngularVelocity`'s adds
//   `ParentGroup.RootPart == this` (1097-1109), `GetMass` is
//   `pa is null ? 0 : pa.Mass` (2712-2716), `SceneObjectGroup.GetCenterOfMass`
//   keeps its zero sum when the total mass is zero (`SceneObjectGroup.cs`
//   6538-6543, `if (totmass == 0) totmass = 0; else totmass = 1 / totmass;`),
//   and both writes return at `pa == null || !pa.IsPhysical`
//   (`SceneObjectPart.cs` 2254-2257 and 2279-2282) without storing anything.
//   `llGetEnergy` answers its hardcoded `1.0f` (`LSLSystemAPI.cs` 17493) all
//   the same. This is the one section that runs the two writes, and it runs
//   them where the pin refuses them, so the recording carries the refusal and
//   not a landing: a Ferroan frame holds no actor for a part its region does
//   not place (`StoredScene::holds_actor`), and the landing is proved beside
//   the recording by the Jolt test, which is the only place a real body exists.
//
// - body: the row's stand-in-actor state, the technique `MassScopeTests.cs`
//   and `PhysicsStatusAndReadoutTests.cs` use because the harness runs no live
//   physics. The part carries `PrimFlags.Physics` and a `NullPhysicsActor`
//   subclass that answers `IsPhysical` true and stores the velocity and spin
//   the part's own setter writes to it. It runs the read script and **both
//   write scripts**, which is the one place the pin's two setters land: the
//   stand-in is physical, so the guard at `SceneObjectPart.cs` 2254-2257 and
//   2279-2282 passes and both assignments (2262, 2287) run. The part stands at
//   180 degrees about z, so the pair of write runs records the local frame's
//   turn and not two different values — `<3, -1, 0>` and `<1, 0, 0>` unturned,
//   `<-3, 1, 0>` and `<-1, 0, 0>` turned — and the three runs share one part,
//   so the stand-in's vectors carry from one to the next exactly as the
//   replay's stored fields do.
//
//   `Body` is not this stand-in. It overrides seven members (79-85) where this
//   one overrides four, and the difference that matters here is `Orientation`:
//   `Body`'s is a settable auto-property that starts at the identity (84), this
//   one's is a fixed value carried from the constructor that swallows the write.
//   It has to carry the turn itself rather than take it from the part:
//   `RotationOffset`'s getter takes a root's rotation from the actor (1004-1008)
//   and `GetWorldRotation` asks that getter (2760-2765), so the local write's
//   own `pVel *= GetWorldRotation()` (2259-2260) overwrites the rezzed turn with
//   `NullPhysicsActor.Orientation`'s identity (771-775) before it applies it,
//   and the two write runs would answer the same four lines. `Mass` stays the
//   base `0f` (`PhysicsActor.cs` 722) and `CenterOfMass` its `Vector3.Zero`
//   (745), neither of which `Body` overrides either, so no literal this file
//   invented enters the mass and centre reads.
//
// - linkset: a root and a child, each with its own stand-in carrying a
//   different motion, and the script running in the **child**. This is where
//   the three motion reads part company, which is the distinction the row's
//   citations turn on: `llGetVel` answers `m_host.Velocity`, the part the
//   script is in (`LSLSystemAPI.cs` 2121), `llGetOmega` answers
//   `RootPart.AngularVelocity` (2139), and `llGetMass` answers
//   `group.GetMass()`, the sum over every part (2378 over
//   `SceneObjectGroup.cs` 6504-6512). The child's script therefore speaks the
//   child's velocity and the root's spin, and the section records the root's
//   and the child's stored vectors beside the run, which is how the two are
//   told apart on the C# side too. Neither part carries the Physics flag, so
//   `GetCenterOfMass` takes the computed branch and the child stands at the
//   root's position: with every mass zero the sum is zero and the pin's
//   zero-total guard answers `Vector3.Zero` where a plain division would answer
//   NaN, which the script's own `F` formatter would spell `nan`.
//
// - weight: the mass scope, `MassScopeTests.cs`'s own shape. A root and a
//   linked child, each holding a `NullPhysicsActor` that overrides only `Mass`
//   — 1.25 and 2.5 there, and 1.25 + 2.5 what `llGetMass` answers from the
//   **child** (`LSLSystemAPI.cs` 2372-2379 over `SceneObjectGroup.GetMass`),
//   `llGetMassMKS` 100 times it (2381), and `llGetObjectMass` of either key
//   the same number (2389-2399). This is the one section whose lines a replay
//   cannot match byte for byte, and the reason is the one the whole recording
//   is built around: the number below is a literal this file invented, because
//   the pin's harness holds no body, while Ferroan's mass is Jolt's own body
//   mass for the part's shape and density (`OwnMass`, floored at
//   `MIN_DYNAMIC_MASS`). Copying a Jolt mass into this file would make the
//   recording mirror the implementation and witness nothing, so the replay
//   matches this section by the relations the recording witnesses — the child
//   and the root answer the same mass, the MKS is a hundred times it, and both
//   object-mass keys answer the group's — and the magnitudes are proved by
//   Ferroan's own worker-backed tests. `docs/found/Q465.md` carries the same.
//
// Every section's reads are the script's own, said on channel 0 and recorded
// as hex, with the float text the set's shared `F`/`V` pair spells exactly —
// a sign, a 24-bit mantissa and an exponent — so no LSL `(string)` coercion
// and no culture enters. `llGetObjectMass` is asked four ways in the read
// script: the root's own key, the child's key (a key no part carries outside
// the linkset and weight sections, so the pin's `World?.GetScenePresence(key)
// == null` arm, `LSLSystemAPI.cs` 2395), a key `UUID.TryParse` refuses, and the
// zero key, which parses and names nothing. The wearer branches — `llGetVel`'s
// and `llGetMass`'s `GetScenePresence(group.AttachedAvatar)` reads and
// `llGetObjectMass`'s presence arm — are Q465a's, with the avatar's mass, and
// no script here wears anything.
//
// The runs rezz into the placed part (the harness's `RezScriptInto`), as the
// inertia and scale sections run; the answers are the engine's and the part's.

namespace Ferroan.ScriptOracle;

// The stand-in's base. `GlobalUsings.cs` carries every using the oracle's
// files share and this one is not among them, so the set names it itself.
using OpenSim.Region.PhysicsModules.SharedBase;

internal static partial class Program
{
    private sealed class VelocityMassSet : RecordingSet
    {
        public override string Name => "velocity-mass";

        public override string Record(string revision, bool yengine) =>
            RunVelocityMass(revision, yengine);

        public override IEnumerable<(string Name, string Text)> Inputs =>
            new[]
            {
                ("velocity-mass-read.lsl", VelocityMassReadScript),
                ("velocity-mass-set.lsl", VelocityMassSetScript),
                ("velocity-mass-set-local.lsl", VelocityMassSetLocalScript),
                ("velocity-mass-weight.lsl", VelocityMassWeightScript),
            };
    }

    // ── The keys the scripts name ────────────────────────────────────────────

    /// The root part's key, `Source` spelled: the section's part is created
    /// with it, so `llGetObjectMass` of it names a part the scene holds.
    private const string VelocityMassRootKey = "00000000-0000-0000-0000-000000001111";

    /// The child's key, a key of the same shape no other set claims. Outside
    /// the linkset and weight sections it names nothing, which is the pin's
    /// absent-presence arm; inside them, it names the child and so the group.
    private const string VelocityMassChildKey = "00000000-0000-0000-0000-000000004444";

    /// The zero key: `UUID.TryParse` accepts it and no scene object carries it.
    private const string VelocityMassNilKey = "00000000-0000-0000-0000-000000000000";

    /// The two stand-in masses `MassScopeTests.cs` 29 gives, and their sum: the
    /// root's, the child's, and what the linked pair answers together.
    private const float VelocityMassRootMass = 1.25f;
    private const float VelocityMassChildMass = 2.5f;

    // ── The scripts ──────────────────────────────────────────────────────────

    /// The three sections that run it share one read script, so the same ten
    /// answers are recorded in all of them and a section's difference is the
    /// part's state and not the script's.
    private static string VelocityMassReadScript => VelocityMassScript(
        "        llSay(0, \"vel \" + V(llGetVel()));\n"
        + "        llSay(0, \"omega \" + V(llGetOmega()));\n"
        + "        llSay(0, \"mass \" + F(llGetMass()));\n"
        + "        llSay(0, \"mks \" + F(llGetMassMKS()));\n"
        + "        llSay(0, \"energy \" + F(llGetEnergy()));\n"
        + "        llSay(0, \"com \" + V(llGetCenterOfMass()));\n"
        + "        llSay(0, \"om-root \" + F(llGetObjectMass(\"" + VelocityMassRootKey + "\")));\n"
        + "        llSay(0, \"om-child \" + F(llGetObjectMass(\"" + VelocityMassChildKey + "\")));\n"
        + "        llSay(0, \"om-bad \" + F(llGetObjectMass(\"not-a-key\")));\n"
        + "        llSay(0, \"om-nil \" + F(llGetObjectMass(\"" + VelocityMassNilKey + "\")));\n");

    /// The global frame's write, followed by the two reads a caller can make of
    /// it. The ask is the same in both write scripts, and the part stands at a
    /// half turn about z, so the pair of runs records the local frame's turn and
    /// not two different values: `<3, -1, 0>` and `<1, 0, 0>` here, and
    /// `<-3, 1, 0>` and `<-1, 0, 0>` in the local one.
    private static string VelocityMassSetScript => VelocityMassScript(
        "        llSetVelocity(<3, -1, 0>, 0);\n"
        + "        llSetAngularVelocity(<1, 0, 0>, 0);\n"
        + "        llSay(0, \"vel \" + V(llGetVel()));\n"
        + "        llSay(0, \"omega \" + V(llGetOmega()));\n");

    private static string VelocityMassSetLocalScript => VelocityMassScript(
        "        llSetVelocity(<3, -1, 0>, 1);\n"
        + "        llSetAngularVelocity(<1, 0, 0>, 1);\n"
        + "        llSay(0, \"vel \" + V(llGetVel()));\n"
        + "        llSay(0, \"omega \" + V(llGetOmega()));\n");

    /// The weight section's script: the four mass answers, from the child of a
    /// linked pair whose stand-ins carry the two masses above.
    private static string VelocityMassWeightScript => VelocityMassScript(
        "        llSay(0, \"mass \" + F(llGetMass()));\n"
        + "        llSay(0, \"mks \" + F(llGetMassMKS()));\n"
        + "        llSay(0, \"om-root \" + F(llGetObjectMass(\"" + VelocityMassRootKey + "\")));\n"
        + "        llSay(0, \"om-child \" + F(llGetObjectMass(\"" + VelocityMassChildKey + "\")));\n");

    private static string VelocityMassScript(string body)
    {
        var sb = new StringBuilder(ExactText);
        sb.Append("default\n{\n    state_entry()\n    {\n");
        sb.Append(body);
        sb.Append("    }\n}\n");
        return sb.ToString();
    }

    // ── The stand-in actors ──────────────────────────────────────────────────

    /// <summary>
    /// The row's stand-in: a <see cref="NullPhysicsActor"/> that answers
    /// <c>IsPhysical</c> true, stores the motion the part's own setter writes to
    /// it, and optionally carries the rotation the part stands at. Everything
    /// else is left alone: <see cref="NullPhysicsActor.Mass"/> stays its
    /// <c>0f</c> and its <see cref="NullPhysicsActor.CenterOfMass"/> its
    /// <c>OpenMetaverse.Vector3.Zero</c>, as <c>PhysicsStatusAndReadoutTests</c>'
    /// <c>Body</c> leaves them, so the mass and centre reads answer the pin's
    /// zeros and no literal this file invented enters those sections.
    /// </summary>
    private sealed class VelocityMassActor : NullPhysicsActor
    {
        private OpenMetaverse.Vector3 m_velocity = OpenMetaverse.Vector3.Zero;
        private OpenMetaverse.Vector3 m_spin = OpenMetaverse.Vector3.Zero;
        private readonly OpenMetaverse.Quaternion m_orientation;

        /// A stand-in that carries no orientation of its own, which is what
        /// <see cref="NullPhysicsActor.Orientation"/> answers: the identity. Only
        /// the linkset section uses it, and that section records no rotation, so
        /// what this one answers there reaches no line.
        public VelocityMassActor(OpenMetaverse.Vector3 velocity, OpenMetaverse.Vector3 spin)
            : this(velocity, spin, OpenMetaverse.Quaternion.Identity)
        {
        }

        /// A stand-in that carries the rotation the part stands at. The body
        /// section needs one, for the reason the <see cref="Orientation"/>
        /// override below gives.
        public VelocityMassActor(
            OpenMetaverse.Vector3 velocity,
            OpenMetaverse.Vector3 spin,
            OpenMetaverse.Quaternion orientation)
        {
            m_velocity = velocity;
            m_spin = spin;
            m_orientation = orientation;
        }

        public override bool IsPhysical
        {
            get { return true; }
            set { }
        }

        /// <summary>
        /// The base class answers <c>Quaternion.Identity</c> and swallows the
        /// write (<c>PhysicsActor.cs</c> 771-775), and
        /// <c>SceneObjectPart.RotationOffset</c>'s getter writes
        /// <c>m_rotationOffset = actor.Orientation</c> for a part with an actor
        /// and no parent (1004-1008, under the guard at 1005 — which tests the
        /// actor and the parent and **not** the physical bit), so
        /// <c>GetWorldRotation()</c> (2760-2765) answers the actor's rotation and
        /// not the one the part was rezzed with. A stand-in that carries no
        /// orientation therefore erases that turn the first time anything reads
        /// it, including the local write's own <c>pVel *= GetWorldRotation()</c>
        /// (2259-2260, 2284-2285): measured with the base class's identity,
        /// <c>llSetVelocity(&lt;3, -1, 0&gt;, TRUE)</c> on a part standing at a
        /// half turn about z answered <c>&lt;3, -1, 0&gt;</c> and not
        /// <c>&lt;-3, 1, 0&gt;</c>, so the pin's turn left no trace in the
        /// recording at all. The body section hands this override the half turn
        /// so the pair of write runs witnesses it. The write is swallowed, as
        /// <see cref="IsPhysical"/> swallows its own, so the orientation stays
        /// what the section set it to and no run can move it.
        /// </summary>
        public override OpenMetaverse.Quaternion Orientation
        {
            get { return m_orientation; }
            set { }
        }

        public override OpenMetaverse.Vector3 Velocity
        {
            get { return m_velocity; }
            set { m_velocity = value; }
        }

        public override OpenMetaverse.Vector3 RotationalVelocity
        {
            get { return m_spin; }
            set { m_spin = value; }
        }
    }

    /// <summary>
    /// <c>MassScopeTests.cs</c> 32-37's <c>Weighted</c> under another name: a
    /// <see cref="NullPhysicsActor"/> that overrides <c>Mass</c> and nothing
    /// else, so <c>IsPhysical</c> stays false and the part's <c>GetMass</c> —
    /// which tests the actor for null and not for the physical bit
    /// (<c>SceneObjectPart.cs</c> 2712-2716) — still answers the literal.
    /// </summary>
    private sealed class VelocityMassWeight : NullPhysicsActor
    {
        private readonly float m_mass;

        public VelocityMassWeight(float mass) => m_mass = mass;

        public override float Mass => m_mass;
    }

    /// 180 degrees about z, the turn that makes the local frame's ask answer a
    /// different vector from the global one without a rounding entering it:
    /// <c>(3, -1, 0)</c> turns to <c>(-3, 1, 0)</c> and <c>(1, 0, 0)</c> to
    /// <c>(-1, 0, 0)</c>.
    private static readonly OpenMetaverse.Quaternion VelocityMassTurn =
        new(0f, 0f, 1f, 0f);

    // ── The run ──────────────────────────────────────────────────────────────

    /// <summary>
    /// The four sections, each in a harness of its own so no section's part,
    /// flag or stand-in reaches the next.
    /// </summary>
    private static string RunVelocityMass(string revision, bool yengine)
    {
        var sb = new StringBuilder();
        Line(sb, "pin " + revision);

        // ── rest: the actor-less part, every read and both guards ──
        using (var h = VelocityMassHarness(yengine))
        {
            var part = NewVelocityMassPart("VMRest", VelocityMassRootKey, OpenMetaverse.Quaternion.Identity);
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            Line(sb, "section rest");
            Line(sb, "engine " + h.Engine.Name);
            RunVelocityMassSection(h, sb, part, "read", VelocityMassReadScript, 10);
            RunVelocityMassSection(h, sb, part, "set", VelocityMassSetScript, 2);
            RunVelocityMassSection(h, sb, part, "set-local", VelocityMassSetLocalScript, 2);
        }

        // ── body: the flag and the stand-in, at a turn ──
        using (var h = VelocityMassHarness(yengine))
        {
            var part = NewVelocityMassPart("VMBody", VelocityMassRootKey, VelocityMassTurn);
            var group = new SceneObjectGroup(part);
            h.Scene.AddNewSceneObject(group, false);
            group.AbsolutePosition = PrimAt;
            // The flag after the part is in the scene, as the inertia set's
            // physical section sets it, and the stand-in after the flag: the
            // scene holds no physics module, so nothing here makes an actor of
            // its own and the one below is the only one the part ever holds.
            part.AddFlag(PrimFlags.Physics);
            part.PhysActor = new VelocityMassActor(
                new OpenMetaverse.Vector3(1f, 2f, 3f),
                new OpenMetaverse.Vector3(0f, 0f, 0.5f),
                VelocityMassTurn);
            Line(sb, "section body");
            Line(sb, "engine " + h.Engine.Name);
            // The three runs share `part`, so the stand-in's two vectors carry
            // from one run to the next: the read sees the seeded pair, the
            // global write overwrites both and reads them back unturned, and
            // the local write overwrites both again and reads them back turned
            // by the half turn about z the stand-in carries — `<3, -1, 0>` to
            // `<-3, 1, 0>` and `<1, 0, 0>` to `<-1, 0, 0>`.
            //
            // The stand-in has to carry that turn itself, and the part cannot
            // carry it for it: the local write's own `pVel *= GetWorldRotation()`
            // (2259-2260, and 2284-2285 for the spin) asks the getter at 1004-1008,
            // and that getter writes `m_rotationOffset = actor.Orientation`
            // before it answers, so the rotation the part was rezzed with is
            // overwritten by the very call that reads it. With
            // `NullPhysicsActor.Orientation`'s identity (771-775) the local write
            // therefore turns nothing and answers exactly what the global one
            // answers, leaving 2259-2260 with no trace in the recording at all.
            RunVelocityMassSection(h, sb, part, "read", VelocityMassReadScript, 10);
            RunVelocityMassSection(h, sb, part, "set", VelocityMassSetScript, 2);
            RunVelocityMassSection(h, sb, part, "set-local", VelocityMassSetLocalScript, 2);
        }

        // ── linkset: the child's script, the root's motion ──
        using (var h = VelocityMassHarness(yengine))
        {
            var rootPart = NewVelocityMassPart("VMRoot", VelocityMassRootKey, OpenMetaverse.Quaternion.Identity);
            var childPart = NewVelocityMassPart("VMChild", VelocityMassChildKey, VelocityMassTurn);
            var rootGroup = new SceneObjectGroup(rootPart);
            var childGroup = new SceneObjectGroup(childPart);
            h.Scene.AddNewSceneObject(rootGroup, false);
            h.Scene.AddNewSceneObject(childGroup, false);
            rootGroup.LinkToGroup(childGroup);
            // As the inertia set's linkset section requires: the script's host
            // resolves through this very lookup (PhloxEngine.cs).
            Require(h.Scene.GetSceneObjectPart(childPart.LocalId) != null,
                "the scene does not resolve the child part after linking");
            rootGroup.AbsolutePosition = PrimAt;
            // Neither part carries the Physics flag, so `GetCenterOfMass` takes
            // the computed branch, and both hold a stand-in: the root's for the
            // spin `llGetOmega` answers and the child's for the velocity
            // `llGetVel` answers, the two standing at different numbers so the
            // script's two vectors cannot be one another's. Both take the
            // two-argument stand-in and so carry the identity as their
            // orientation: this section runs the read script alone, and neither
            // its ten lines nor its four field lines carries a rotation, so what
            // the stand-in answers there reaches nothing.
            rootPart.PhysActor = new VelocityMassActor(
                new OpenMetaverse.Vector3(7f, 0f, 0f),
                new OpenMetaverse.Vector3(0f, 0f, 1f));
            childPart.PhysActor = new VelocityMassActor(
                new OpenMetaverse.Vector3(0f, 4f, 0f),
                new OpenMetaverse.Vector3(0f, 0f, 2f));
            var root = rootGroup.RootPart;
            var child = childPart;
            Line(sb, "section linkset");
            Line(sb, "engine " + h.Engine.Name);
            RunVelocityMassSection(h, sb, child, "read", VelocityMassReadScript, 10,
                "root-vel " + V(root.Velocity),
                "child-vel " + V(child.Velocity),
                "root-omega " + V(root.AngularVelocity),
                "child-omega " + V(child.AngularVelocity));
        }

        // ── weight: the mass scope, MassScopeTests' own shape ──
        using (var h = VelocityMassHarness(yengine))
        {
            var rootPart = NewVelocityMassPart("VMWeight", VelocityMassRootKey, OpenMetaverse.Quaternion.Identity);
            var childPart = NewVelocityMassPart("VMWeightChild", VelocityMassChildKey, OpenMetaverse.Quaternion.Identity);
            var rootGroup = new SceneObjectGroup(rootPart);
            var childGroup = new SceneObjectGroup(childPart);
            h.Scene.AddNewSceneObject(rootGroup, false);
            h.Scene.AddNewSceneObject(childGroup, false);
            rootGroup.LinkToGroup(childGroup);
            Require(h.Scene.GetSceneObjectPart(childPart.LocalId) != null,
                "the scene does not resolve the child part after linking");
            Require(rootGroup.PrimCount == 2, "the weight linkset does not hold two parts");
            rootGroup.AbsolutePosition = PrimAt;
            rootPart.PhysActor = new VelocityMassWeight(VelocityMassRootMass);
            childPart.PhysActor = new VelocityMassWeight(VelocityMassChildMass);
            Line(sb, "section weight");
            Line(sb, "engine " + h.Engine.Name);
            RunVelocityMassSection(h, sb, childPart, "weight", VelocityMassWeightScript, 4);
        }

        return sb.ToString();
    }

    /// <summary>
    /// A harness for the four sections: the chat throttle's config the said
    /// runs use and the ChatModule that records every llSay, as the inertia
    /// harness is.
    /// </summary>
    private static SchedulerHarness VelocityMassHarness(bool yengine)
    {
        var h = new SchedulerHarness(cfg => cfg.AddConfig("Chat"), withYEngine: yengine);
        RequireEngines(h, yengine);
        SceneHelpers.SetupSceneModules(h.Scene, h.Config, new ChatModule());
        return h;
    }

    /// <summary>
    /// A section's part: the default shape at the harness's own placement,
    /// named and keyed as the other sets' are, and stood at
    /// <paramref name="rotation"/> so the local-frame turn has something to
    /// turn.
    /// </summary>
    private static SceneObjectPart NewVelocityMassPart(
        string name, string key, OpenMetaverse.Quaternion rotation) =>
        new(Owner, PrimitiveBaseShape.Default, OpenMetaverse.Vector3.Zero, rotation,
            OpenMetaverse.Vector3.Zero)
        {
            Name = name,
            UUID = new OpenMetaverse.UUID(key),
        };

    /// <summary>
    /// One section run: rez <paramref name="script"/> into
    /// <paramref name="part"/>, pump until it settled on its cases and waits,
    /// and write the run's lines — its name, its script's hash, every line it
    /// said and the queue it left — then any field lines the caller asked for,
    /// read after the run. The run fails loudly unless the script settled.
    /// </summary>
    private static void RunVelocityMassSection(
        SchedulerHarness h, StringBuilder sb, SceneObjectPart part,
        string name, string script, int says, params string[] fields)
    {
        int before = h.SaidOn.Count;
        OpenMetaverse.UUID item = h.RezScriptInto(part, script);
        var tap = new EventTap(h, item);
        if (!tap.PumpUntil(() => h.RunStateOf(item) == "Waiting", Cap))
            throw new InvalidOperationException(
                "the velocity-mass " + name + " script did not settle: " + h.Diagnose(item));
        // A fixed window after it, so a line that comes later is recorded too.
        tap.PumpFor(TimeSpan.FromMilliseconds(500));
        if (h.RunStateOf(item) != "Waiting")
            throw new InvalidOperationException(
                "the velocity-mass " + name + " script is " + h.RunStateOf(item));
        var runSaid = h.SaidOn.Skip(before).ToList();
        if (runSaid.Count != says)
            throw new InvalidOperationException(
                $"the velocity-mass {name} run said {runSaid.Count} lines, not {says}");
        Line(sb, "run " + name);
        Line(sb, "script " + Hex(SHA256.HashData(Encoding.UTF8.GetBytes(script))));
        foreach (var (channel, message) in runSaid)
        {
            if (channel != 0)
                throw new InvalidOperationException(
                    "the velocity-mass " + name + " script said on channel " + channel);
            Line(sb, "said " + channel + " " + Hex(Encoding.UTF8.GetBytes(message)));
        }
        Line(sb, "queue " + tap.Queue().Count);
        foreach (var field in fields)
            Line(sb, field);
    }
}